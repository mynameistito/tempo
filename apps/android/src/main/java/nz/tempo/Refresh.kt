package nz.tempo

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import androidx.work.*
import java.time.ZoneId
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit

fun Context.deferSync(){
    val constraints=Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
    val task=OneTimeWorkRequest.Builder(Refresh::class.java).setConstraints(constraints).build()
    WorkManager.getInstance(applicationContext).enqueueUniqueWork("sync",ExistingWorkPolicy.APPEND_OR_REPLACE,task)
}
// Start user actions immediately. WorkManager still retries if the process
// dies, the network is offline or the first upload fails.
fun Context.sendRingAction() {
    val app=applicationContext
    if(!app.getSharedPreferences("local",Context.MODE_PRIVATE).getBoolean("paired",false)) return
    val fallback=OneTimeWorkRequest.Builder(Refresh::class.java)
        .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
        .setInitialDelay(5,TimeUnit.SECONDS).build()
    WorkManager.getInstance(app).enqueueUniqueWork("ring-actions",ExistingWorkPolicy.APPEND_OR_REPLACE,fallback)
    kotlin.concurrent.thread(name="Tempo action upload",isDaemon=true) {
        if(!SyncClient(app).syncPending()) android.util.Log.i("Tempo","Alert sync queued for retry")
    }
}

class Refresh(private val app:Context,params:WorkerParameters):Worker(app,params){
    override fun doWork():Result{
        if(!app.getSharedPreferences("local",Context.MODE_PRIVATE).getBoolean("paired",false)) return Result.success()
        return if(SyncClient(app).syncPending()) Result.success() else if(runAttemptCount<6) Result.retry() else Result.failure()
    }
}

class SyncClient(private val app:Context){
    private external fun sync(path:String,zone:String,boot:String,actions:String):Boolean
    fun pushToken(ignored:String)=app.getSharedPreferences("local",Context.MODE_PRIVATE).getString("push","") ?: ""
    fun token(id:String)=app.readCredential(id)
    fun applyPlan(payload:String):String{
        val task=FutureTask{app.reconcile(payload)}
        Handler(Looper.getMainLooper()).post(task)
        return task.get(15,TimeUnit.SECONDS)
    }
    fun syncPending():Boolean{
        System.loadLibrary("tempo")
        val actions=app.store().getString("actions","[]")!!
        val ok=sync(app.filesDir.absolutePath,ZoneId.systemDefault().id,Settings.Global.getString(app.contentResolver,Settings.Global.BOOT_COUNT),actions)
        if(ok && actions!="[]"){
            Handler(Looper.getMainLooper()).post {
                if(actions==app.store().getString("actions","[]")) app.store().edit().remove("actions").apply()
            }
        }
        return ok
    }
}

class Hints:com.google.firebase.messaging.FirebaseMessagingService(){
    override fun onMessageReceived(message:com.google.firebase.messaging.RemoteMessage){
        if(message.data["hint"]=="refresh") deferSync()
    }
    override fun onNewToken(token:String){
        getSharedPreferences("local",Context.MODE_PRIVATE).edit().putString("push",token).apply()
        deferSync()
    }
}
fun Context.enableHints(){
    if(com.google.firebase.FirebaseApp.getApps(this).isEmpty())return
    val messaging=com.google.firebase.messaging.FirebaseMessaging.getInstance()
    messaging.isAutoInitEnabled=true
    messaging.token.addOnSuccessListener { token ->
        getSharedPreferences("local",Context.MODE_PRIVATE).edit().putString("push",token).apply()
        deferSync()
    }.addOnFailureListener{
        store().edit().putString("result","Background sync hints unavailable").apply()
    }
}
