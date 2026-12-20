import { Miniflare } from "miniflare"
import { mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { spawn } from "node:child_process"
import { randomUUID } from "node:crypto"

const directory = await mkdtemp(join(tmpdir(),"tempo-worker-"))
const code = randomUUID()
const options = {
  modules: true, scriptPath: ".tools/worker.mjs", compatibilityDate: "2026-04-01",
  compatibilityFlags:["nodejs_compat"],host:"127.0.0.1", port:0,
  durableObjects:{ ACCOUNT:{className:"Account",useSQLite:true} },
  durableObjectsPersist:directory,bindings:{BOOTSTRAP:code}
}
async function run(phase) {
 const mf=new Miniflare(options)
 try {
   const origin=(await mf.ready).origin
   const child=spawn("cargo",["test","-p","tempo","--lib","workerd_clients","--","--ignored","--nocapture"],{
    stdio:"inherit",env:{...process.env,TEMPO_TEST_ORIGIN:origin,TEMPO_TEST_CODE:code,TEMPO_PHASE:phase,TEMPO_TEST_HOME:directory}
   })
   await new Promise((resolve,reject)=>{child.on("error",reject);child.on("exit",value=>value===0?resolve():reject(new Error("Native network test failed")))})
 } finally {await mf.dispose()}
}
try {await run("create");await run("recover")} finally {await rm(directory,{recursive:true,force:true})}
