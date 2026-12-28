package nz.tempo

import android.app.*
import android.content.*
import android.net.Uri
import android.os.*
import android.provider.Settings
import android.media.AudioManager
import android.media.MediaPlayer
import java.time.*
import org.json.*

private const val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
const val CHANNEL = "wake_v1"
fun Context.store() = createDeviceProtectedStorageContext().getSharedPreferences("schedule", Context.MODE_PRIVATE)
fun Context.alarm() = getSystemService(AlarmManager::class.java)
fun Context.notifier() = getSystemService(NotificationManager::class.java)
fun Context.exact() = Build.VERSION.SDK_INT < 31 || alarm().canScheduleExactAlarms()
fun Context.channel() {
    notifier().createNotificationChannel(NotificationChannel(CHANNEL,"Ringing alarms", NotificationManager.IMPORTANCE_HIGH).apply {
        setSound(null,null)
        lockscreenVisibility = Notification.VISIBILITY_PUBLIC
    })
}
fun Context.openApp() = PendingIntent.getActivity(this, 0, Intent(this, Main::class.java), flags)
fun JSONObject.token() = getString("occurrence") + ":" + getInt("count")
fun Context.signal(key:String, token:String, action:String="fire"): PendingIntent =
    PendingIntent.getBroadcast(this, 0, Intent(this, Receiver::class.java)
        .setAction(action).setData(Uri.Builder().scheme("tempo").authority("ring").appendPath(key).appendPath(token).build()), flags)
fun Context.report():String {
    channel()
    val audio = getSystemService(AudioManager::class.java)
    val power = getSystemService(PowerManager::class.java)
    val full = Build.VERSION.SDK_INT < 34 || notifier().canUseFullScreenIntent()
    val visible = notifier().areNotificationsEnabled() && notifier().getNotificationChannel(CHANNEL).importance >= 4
    val next = schedules().minOfOrNull { it.getLong("at") }
    return listOf("Exact alarms  " + exact(), "High priority notifications  " + visible,
        "Full screen  " + full, "Battery optimised  " + !power.isIgnoringBatteryOptimizations(packageName),
        "Alarm volume  " + audio.getStreamVolume(AudioManager.STREAM_ALARM),
        "Next local  " + (next?.let { java.util.Date(it).toString() } ?: "None"),
        store().getString("result","No schedule yet"), "Samsung • Keep Tempo out of Sleeping and Deep sleeping apps.").joinToString("\n")
}
fun Context.schedules() = store().all.filterKeys { it.startsWith("r:") }.values.map { JSONObject(it.toString()) }
fun Context.cancelRing(r:JSONObject) {
    val key = r.getString("key")
    alarm().cancel(signal(key,r.token()))
    store().edit().remove("r:$key").remove("ok:$key").commit()
}
fun Context.arm(r:JSONObject):Boolean {
    val key = r.getString("key")
    val at = r.getLong("at")
    val i = signal(key,r.token())
    if (!store().edit().putString("r:$key", r.toString()).commit()) return false
    return try {
        check(exact()) { "Exact alarms disabled" }
        if (!r.isNull("alarm")) alarm().setAlarmClock(AlarmManager.AlarmClockInfo(at,openApp()),i)
        else alarm().setExactAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP,
            SystemClock.elapsedRealtime() + (at - System.currentTimeMillis()).coerceAtLeast(0),i)
        store().edit().putBoolean("ok:$key",true).putString("result","Scheduled " + java.util.Date(at)).commit()
        true
    } catch(e:RuntimeException) {
        store().edit().putBoolean("ok:$key",false).putString("result","Scheduling failed: " + e.javaClass.simpleName).commit()
        false
    }
}
fun nextAlarm(r:JSONObject,from:Long):JSONObject? {
    val a = r.optJSONObject("alarm") ?: return null
    val zone = ZoneId.of(a.getString("zone").ifEmpty { ZoneId.systemDefault().id })
    val days = a.getInt("days")
    if(days==0 && from>=r.getLong("at")) return null
    val floor = maxOf(a.getLong("after"),from)
    val first = Instant.ofEpochMilli(floor).atZone(zone).toLocalDate()
    for(i in 0L..8L) {
        val date = if(!a.isNull("date")) LocalDate.parse(a.getString("date")) else first.plusDays(i)
        if(days!=0 && days and (1 shl (date.dayOfWeek.value-1))==0) continue
        val time = date.atStartOfDay().plusMinutes(a.getLong("minute"))
        val valid = zone.rules.getTransition(time)?.takeIf { it.isGap }?.dateTimeAfter ?: time
        val at = valid.atZone(zone).withEarlierOffsetAtOverlap().toInstant().toEpochMilli()
        if(at>floor) return JSONObject(r.toString()).put("at",at).put("occurrence",r.getString("version")+"-"+at)
    }
    return null
}
class Receiver:BroadcastReceiver() {
    override fun onReceive(c:Context,i:Intent) {
        val now=System.currentTimeMillis()
        if(i.data==null) {
            if(i.action==Intent.ACTION_BOOT_COMPLETED && c.getSharedPreferences("local",Context.MODE_PRIVATE).getBoolean("paired",false)) c.deferSync()
            for(r in c.schedules()) {
                val at=r.getLong("at")
                if(r.isNull("alarm") && i.action==Intent.ACTION_TIME_CHANGED) continue
                if(r.getInt("count")==0 && !r.isNull("alarm") && (at<now-600000 || (at>now && i.action==Intent.ACTION_TIMEZONE_CHANGED))) {
                    c.cancelRing(r)
                    nextAlarm(r,now)?.let { c.arm(it) }
                } else if(at>=now-600000) c.arm(r) else c.cancelRing(r)
            }
            return
        }
        val (key,token)=i.data!!.pathSegments
        if(i.action!="fire"){
            val snooze = i.action == "snooze" || i.action == "snoozeAll"
            val all = !snooze || i.action == "snoozeAll" || c.store().getBoolean("all",false)
            RingService.active?.finishRing(token,snooze,all,false)
            return
        }
        val r=JSONObject(c.store().getString("r:$key",null) ?: return)
        if(r.token()!=token) return
        c.cancelRing(r)
        if(r.getInt("count")==0) nextAlarm(r,maxOf(now,r.getLong("at")))?.let { c.arm(it) }
        c.store().edit().putString("handled:"+r.getString("key"),token).commit()
        if(now-r.getLong("at")>600000 && !r.isNull("alarm")) {
            c.store().edit().putString("result","Missed "+java.util.Date(r.getLong("at"))).commit()
            return
        }
        c.startForegroundService(Intent(c,RingService::class.java).putExtra("ring",r.toString()))
    }
}
class PairCamera : com.journeyapps.barcodescanner.CaptureActivity()

class Main:dev.rune.RuneActivity() {
    private external fun initTempo(path:String,zone:String,boot:String)
    override fun onCreate(b:Bundle?) {
        System.loadLibrary("tempo")
        initTempo(filesDir.absolutePath, ZoneId.systemDefault().id, Settings.Global.getString(contentResolver,Settings.Global.BOOT_COUNT))
        super.onCreate(b)
        if (getSharedPreferences("local", MODE_PRIVATE).getBoolean("paired", false)) enableHints()
        channel()
        if(Build.VERSION.SDK_INT>=33 && !notifier().areNotificationsEnabled() && !store().getBoolean("asked",false)){
            store().edit().putBoolean("asked",true).apply()
            requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS),2)
        }
    }
    private val scanned = java.util.concurrent.atomic.AtomicReference("")
    fun bridge(command:String):String {
        when(command){
            "scan" -> runOnUiThread {
                scanned.set("")
                val options = com.journeyapps.barcodescanner.ScanOptions()
                    .setCaptureActivity(PairCamera::class.java)
                    .setDesiredBarcodeFormats(com.journeyapps.barcodescanner.ScanOptions.QR_CODE)
                    .setOrientationLocked(false)
                    .setBeepEnabled(false)
                    .setPrompt("Point at the pairing code in Tempo on your other device")
                startActivityForResult(options.createScanIntent(this), 72)
            }
            "scanResult" -> return scanned.getAndSet("")
            "paired" -> {getSharedPreferences("local",MODE_PRIVATE).edit().putBoolean("paired",true).apply();enableHints()}
            "settings" -> startActivity(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE,packageName))
            "exact" -> if(Build.VERSION.SDK_INT>=31 && !exact()) startActivity(Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,Uri.parse("package:$packageName")))
            "full" -> if(Build.VERSION.SDK_INT>=34) startActivity(Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT,Uri.parse("package:$packageName")))
            "import" -> startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).setType("audio/*").addCategory(Intent.CATEGORY_OPENABLE),71)
            "actions" -> return store().getString("actions","[]")!!
            "report" -> return report()
            else -> {
                if(command.startsWith("clear:")){
                    if(store().getString("actions","[]")==command.substringAfter(':')) store().edit().remove("actions").commit()
                    return "ok"
                }
                if(command.startsWith("saveCredential:")){
                    val credential=JSONObject(command.substringAfter(':'))
                    val id=credential.getString("id")
                    val bytes=credential.getString("token").toByteArray()
                    try {check(dev.rune.RuneCredentials.getOrCreate(this).set("tempo.v1",id.toByteArray(),bytes,null)==null)}
                    finally{bytes.fill(0)}
                    return "ok"
                }
                if(command.startsWith("readCredential:")) return readCredential(command.substringAfter(':'))
                if(command.startsWith("preview")){
                    val media=if(command=="previewCustom") runCatching {
                        MediaPlayer.create(this,Uri.parse(store().getString("custom","")))
                    }.getOrNull() else null
                    val audio=media ?: MediaPlayer.create(this,if(command=="previewBell") R.raw.bell else R.raw.dawn)
                    audio.setOnCompletionListener{it.release()}
                    audio.start()
                    Handler(mainLooper).postDelayed({audio.release()},3000)
                    return "ok"
                }
                return reconcile(command)
            }
        }
        return report()
    }
    override fun onStop(){
        super.onStop()
        if(getSharedPreferences("local",MODE_PRIVATE).getBoolean("paired",false)) deferSync()
    }
    override fun onActivityResult(code:Int,result:Int,data:Intent?) {
        if (code == 72) {
            if (result == RESULT_OK) {
                val value = data?.getStringExtra("SCAN_RESULT").orEmpty()
                scanned.set(if (Regex("P[A-Z2-7]{26}").matches(value)) value else "invalid")
            } else if (checkSelfPermission(android.Manifest.permission.CAMERA) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                scanned.set("unavailable")
            }
            return
        }
        if(code!=71) {super.onActivityResult(code,result,data);return}
        data?.data?.let { uri ->
            contentResolver.takePersistableUriPermission(uri,Intent.FLAG_GRANT_READ_URI_PERMISSION)
            store().edit().putString("custom",uri.toString()).apply()
        }
    }
}

fun Context.readCredential(id:String):String{
    val result=dev.rune.RuneCredentials.getOrCreate(this).get("tempo.v1",id.toByteArray())
    check(result[0]=="ok")
    val bytes=result[1] as ByteArray
    return try{String(bytes,Charsets.UTF_8)}finally{bytes.fill(0)}
}
fun Context.reconcile(command:String):String{
                val payload=JSONObject(command)
                store().edit().putBoolean("all",payload.optBoolean("all")).apply()
                val items=payload.getJSONArray("rings")
                val actions=payload.getJSONArray("actions")
                val dismissed = mutableSetOf<String>()
                for(index in 0 until actions.length()){
                    val a=actions.getJSONObject(index)
                    if(a.isNull("until")) dismissed.add(a.getString("occurrence"))
                }
                val timers=payload.getJSONArray("timers")
                val running=(0 until timers.length()).map { timers.getString(it) }.toSet()
                fun stopped(r:JSONObject)=r.getString("occurrence") in dismissed ||
                    (r.isNull("alarm") && r.getString("occurrence") !in running)
                val service = RingService.active
                service?.rings?.values?.toList()?.filter { stopped(it) }
                    ?.forEach { service.finishRing(it.token(),false,false,false) }
                schedules().filter { stopped(it) }.forEach { cancelRing(it) }
                for(index in 0 until actions.length()){
                    val a=actions.getJSONObject(index)
                    if(a.getString("occurrence") in dismissed) continue
                    val token=a.getString("occurrence")+":"+a.getInt("count")
                    RingService.active?.finishRing(token,false,false,false,a.optLong("until",0))
                }
                val keys=mutableSetOf<String>()
                val ack=JSONObject()
                for(j in 0 until items.length()){
                    val r=items.getJSONObject(j)
                    if(r.getString("occurrence") in dismissed) continue
                    val key=r.getString("key")
                    if(r.getInt("count")>0 && schedules().any{it.token()==r.token()}) continue
                    keys.add(key)
                    val old=store().getString("r:$key",null)?.let { JSONObject(it) }
                    if(old!=null && old.getString("version")==r.getString("version") && (old.getLong("at")==r.getLong("at")||r.isNull("alarm")) && exact() && store().getBoolean("ok:$key",false)){
                        ack.put(r.getString("version"),old.getLong("at"))
                        continue
                    }
                    if(old!=null) cancelRing(old)
                    if(store().getString("handled:$key","")==r.token()) continue
                    if(r.getLong("at")<System.currentTimeMillis()-600000) continue
                    val ok=arm(r)
                    ack.put(r.getString("version"),if(ok)r.getLong("at") else -1L)
                }
                schedules().filter { !keys.contains(it.getString("key")) && it.getInt("count")==0 }.forEach { cancelRing(it) }
                return ack.toString()
}
