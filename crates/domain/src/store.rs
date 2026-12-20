use super::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, time::Duration};
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Storage: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("Invalid data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Offline queue is full. Sync before making more changes.")]
    Full,
    #[error("Changed on another device. Review and retry.")]
    Conflict,
    #[error("Unsupported database version")]
    Version,
}
type Result<T> = std::result::Result<T, Error>;
pub struct Db(pub Connection);
impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let db = Self(Connection::open(path)?);
        db.0.busy_timeout(Duration::from_secs(10))?;
        match db
            .0
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))?
        {
            0 | 1 => db.0.execute_batch(include_str!("schema.sql"))?,
            2 => (),
            _ => return Err(Error::Version),
        }
        db.0.execute("INSERT OR IGNORE INTO meta VALUES('device',?)", [id()])?;
        Ok(db)
    }
    // Reserve the writer before reading the parent. Deferred transactions can
    // fail to upgrade concurrent readers without invoking SQLite's busy handler.
    fn write_transaction(&self) -> Result<rusqlite::Transaction<'_>> {
        Ok(rusqlite::Transaction::new_unchecked(
            &self.0,
            rusqlite::TransactionBehavior::Immediate,
        )?)
    }
    pub fn get(&self, key: &str) -> Result<String> {
        Ok(self
            .0
            .query_row("SELECT value FROM meta WHERE key=?", [key], |r| r.get(0))
            .optional()?
            .unwrap_or_default())
    }
    pub fn set(&self, key: &str, val: &str) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO meta VALUES(?,?)", [key, val])?;
        Ok(())
    }
    fn events(&self, q: &str) -> Result<Vec<Event>> {
        self.0
            .prepare(q)?
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|x| Ok(serde_json::from_str(&x?)?))
            .collect()
    }
    pub fn all(&self) -> Result<Vec<Event>> {
        self.events("SELECT body FROM state ORDER BY rowid")
    }
    /// On first enrollment, replay the latest local records with fresh parents.
    /// Keep schedule IDs stable and change the cursor and queue atomically.
    pub fn begin_group(&self, url: &str) -> Result<()> {
        self.begin_group_in_slot(url, "")
    }
    pub fn begin_group_in_slot(&self, url: &str, slot: &str) -> Result<()> {
        let tx = self.write_transaction()?;
        tx.execute("DELETE FROM queue", [])?;
        tx.execute("DELETE FROM confirmed", [])?;
        for mut event in self.all()? {
            if event.value.is_none() {
                continue;
            }
            event.parent.clear();
            tx.execute(
                "INSERT INTO queue(id,body) VALUES(?,?)",
                params![event.id, serde_json::to_string(&event)?],
            )?;
        }
        self.set("url", url)?;
        self.set("credential_slot", slot)?;
        self.set("rev", "0")?;
        self.set("devices", "[]")?;
        self.set("last", "")?;
        tx.commit()?;
        Ok(())
    }
    pub fn confirmations(&self) -> Result<std::collections::BTreeMap<String, i64>> {
        Ok(self
            .0
            .prepare("SELECT id,rev FROM confirmed")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn queue(&self) -> Result<Vec<Event>> {
        self.events("SELECT body FROM queue ORDER BY seq LIMIT 32")
    }
    /// Dismiss the entire occurrence, including a local or concurrent snooze.
    /// A new recurrence or timer generation has a different occurrence ID.
    pub fn record_action(&self, occurrence: &str, count: u32, until: Option<Ms>) -> Result<()> {
        let count = if until.is_none() { 0 } else { count };
        let key = format!("action-{occurrence}-{count}");
        for _ in 0..3 {
            let previous = self.all()?.into_iter().find(|e| e.key == key);
            if let Some(old) = &previous
                && (until.is_some()
                    || matches!(
                        old.value.as_ref().map(|v| &v.item),
                        Some(Item::Action { until: None, .. })
                    ))
            {
                return Ok(());
            }
            let result = self.save(&Event {
                id: id(),
                key: key.clone(),
                parent: previous.map(|e| e.id).unwrap_or_default(),
                value: Some(Entry {
                    label: String::new(),
                    targets: vec![],
                    sound: Sound::default(),
                    item: Item::Action {
                        occurrence: occurrence.into(),
                        count,
                        until,
                    },
                }),
            });
            if !matches!(result, Err(Error::Conflict)) {
                return result;
            }
        }
        Err(Error::Conflict)
    }
    pub fn save(&self, e: &Event) -> Result<()> {
        let tx = self.write_transaction()?;
        let prev: Option<String> = tx
            .query_row("SELECT body FROM state WHERE key=?", [&e.key], |r| r.get(0))
            .optional()?;
        if let Some(raw) = prev {
            let old: Event = serde_json::from_str(&raw)?;
            if old.id != e.parent || old.value.is_none() {
                return Err(Error::Conflict);
            }
        } else if !e.parent.is_empty() {
            return Err(Error::Conflict);
        }
        if tx.query_row("SELECT count(*) FROM queue", [], |r| r.get::<_, i64>(0))? >= 10000 {
            return Err(Error::Full);
        }
        let body = serde_json::to_string(e)?;
        tx.execute(
            "INSERT INTO queue(id,body) VALUES(?,?)",
            params![e.id, body],
        )?;
        self.put(e)?;
        tx.commit()?;
        Ok(())
    }
    fn put(&self, e: &Event) -> Result<()> {
        self.0.execute(
            "INSERT INTO state VALUES(?,?) ON CONFLICT(key) DO UPDATE SET body=excluded.body",
            params![e.key, serde_json::to_string(e)?],
        )?;
        Ok(())
    }
    pub fn merge(&self, rev: i64, full: bool, events: &[Event], acked: &[String]) -> Result<()> {
        let tx = self.write_transaction()?;
        if rev < self.get("rev")?.parse().unwrap_or(0) {
            return Err(Error::Conflict);
        }
        for id in acked {
            tx.execute("DELETE FROM queue WHERE id=?", [id])?;
        }
        if full {
            tx.execute("DELETE FROM state", [])?;
            tx.execute("DELETE FROM confirmed", [])?;
        }
        for e in events {
            self.put(e)?;
            // The reply cursor is a conservative upper bound on this version's revision.
            tx.execute(
                "INSERT OR REPLACE INTO confirmed VALUES(?,?,?)",
                params![e.key, e.id, rev],
            )?;
        }
        for pending in self.events("SELECT body FROM queue ORDER BY seq")? {
            self.put(&pending)?;
        }
        self.set("rev", &rev.to_string())?;
        tx.commit()?;
        Ok(())
    }
    pub fn claim(&self, r: &Ring, status: &str) -> Result<bool> {
        Ok(self.0.execute(
            "INSERT OR IGNORE INTO delivery VALUES(?,?,?)",
            params![format!("{}:{}", r.occurrence, r.count), r.at, status],
        )? == 1)
    }
}
