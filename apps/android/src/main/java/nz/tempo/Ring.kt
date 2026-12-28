package nz.tempo

import android.app.*
import android.content.*
import android.graphics.Color
import android.media.*
import android.os.*
import android.view.*
import android.widget.*
import org.json.*
import java.text.DateFormat
import java.util.Date

class RingService:Service(){
    companion object { var active:RingService?=null }
    private val handler=Handler(Looper.getMainLooper())
    @Volatile private var listening=false
    private external fun watch(path:String)
    fun token(id:String)=readCredential(id)
    fun watching(refresh:Boolean):Boolean {
        if(listening && refresh) deferSync()
        return listening
    }
    private fun listenForDismissal(){
        if (listening || !getSystemService(UserManager::class.java).isUserUnlocked ||
            !getSharedPreferences("local",MODE_PRIVATE).getBoolean("paired",false)) return
        listening=true
        kotlin.concurrent.thread(name="Tempo ring sync",isDaemon=true){
            System.loadLibrary("tempo")
            var delay=1000L
            while(listening){
                watch(filesDir.absolutePath)
                if(listening) Thread.sleep(delay)
                delay=(delay*2).coerceAtMost(30000)
            }
        }
    }
    private var player:MediaPlayer?=null
    private lateinit var lock:PowerManager.WakeLock
    val rings=linkedMapOf<String,JSONObject>()
    override fun onBind(i:Intent?)=null
    override fun onCreate(){
        super.onCreate()
        active=this
        lock=getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"tempo:ring")
        channel()
    }
    override fun onStartCommand(i:Intent?,flags:Int,startId:Int):Int{
        val data=i?.getStringExtra("ring") ?: return START_NOT_STICKY
        val r=JSONObject(data)
        if(rings.putIfAbsent(r.token(),r)==null){
            val timeout=r.getJSONObject("sound").getInt("silence").coerceIn(1,60)*60000L
            lock.acquire(timeout+3000)
            if(rings.size==1) {
                show(r)
                listenForDismissal()
            }
            handler.postDelayed({finishRing(r.token(),false,false,false)},timeout)
        }
        return START_NOT_STICKY
    }
    private fun show(r:JSONObject){
        val s=r.getJSONObject("sound")
        val screen=PendingIntent.getActivity(this,0,Intent(this,Ringing::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_NEW_TASK),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        fun action(title:String,key:String)=Notification.Action.Builder(null,title,signal(r.getString("key"),r.token(),key)).build()
        val n=Notification.Builder(this,CHANNEL).setSmallIcon(R.drawable.tempo_alert)
            .setContentTitle(r.getString("label")).setContentText("Tempo • "+DateFormat.getTimeInstance().format(Date(r.getLong("at"))))
            .setDeleteIntent(signal(r.getString("key"),r.token(),"dismiss"))
            .setCategory(Notification.CATEGORY_ALARM).setOngoing(true).setContentIntent(screen).setFullScreenIntent(screen,true)
            .addAction(action("Dismiss everywhere","dismiss"))
        if(r.getInt("count")<s.getInt("limit")) n.addAction(action("Snooze","snooze"))
        startForeground(17,n.build())
        val attr=AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build()
        fun play(custom:Boolean){
            val p=MediaPlayer()
            try {
                p.setAudioAttributes(attr)
                if(custom) p.setDataSource(this,android.net.Uri.parse(store().getString("custom","")))
                else resources.openRawResourceFd(if(s.getString("name")=="Bell") R.raw.bell else R.raw.dawn).use {p.setDataSource(it)}
                p.isLooping=true
                p.prepare()
                if(s.getBoolean("ramp")){
                    for(step in 1..10) handler.postDelayed({if(player===p)p.setVolume(step/10f,step/10f)},(step-1)*2000L)
                    p.setVolume(.1f,.1f)
                }
                p.start()
                player=p
            }catch(e:Exception){
                p.release()
                if(custom) play(false) else store().edit().putString("result","Playback failed: "+e.javaClass.simpleName).apply()
            }
        }
        play(s.getString("name")=="Custom")
        if(s.getBoolean("vibrate")) getSystemService(Vibrator::class.java).vibrate(VibrationEffect.createWaveform(longArrayOf(0,400,500),0),attr)
        Ringing.screen?.draw()
    }
    fun finishRing(token:String,snooze:Boolean,all:Boolean,snoozeAll:Boolean,remote:Long=0){
        val first=token==rings.keys.firstOrNull()
        val r=rings[token] ?: return
        val s=r.getJSONObject("sound")
        val count=r.getInt("count")
        val until=if(remote>System.currentTimeMillis())remote else if((snooze||snoozeAll) && count<s.getInt("limit")) System.currentTimeMillis()+60000L*s.getInt("snooze") else 0
        if(until>0){
            val copy=JSONObject(r.toString()).put("at",until).put("count",count+1).put("key","z:"+r.getString("occurrence"))
            if(!arm(copy)){Toast.makeText(this,"Cannot schedule snooze",Toast.LENGTH_LONG).show();return}
        }
        if(all){
            val pending=JSONArray(store().getString("actions","[]"))
            pending.put(JSONObject().put("occurrence",r.getString("occurrence")).put("count",count).put("until",until))
            store().edit().putString("actions",pending.toString()).commit()
            if(getSystemService(UserManager::class.java).isUserUnlocked) sendRingAction()
        }
        rings.remove(token)
        if(!first)return
        stopSound()
        if(rings.isEmpty()){
            Ringing.screen?.finish()
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        } else show(rings.values.first())
    }
    private fun stopSound(){
        player?.release()
        player=null
        getSystemService(Vibrator::class.java).cancel()
    }
    override fun onDestroy(){
        listening=false
        active=null
        stopSound()
        handler.removeCallbacksAndMessages(null)
        if(lock.isHeld)lock.release()
        super.onDestroy()
    }
}
class Ringing:Activity(){
    companion object {var screen:Ringing?=null}
    override fun onCreate(b:Bundle?){
        super.onCreate(b)
        screen=this
        window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON or WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        draw()
    }
    override fun onDestroy(){if(screen===this)screen=null;super.onDestroy()}
    fun draw(){
        val r=RingService.active?.rings?.values?.firstOrNull() ?: return finish()
        val s=r.getJSONObject("sound")
        val box=LinearLayout(this).apply{orientation=LinearLayout.VERTICAL;gravity=Gravity.CENTER;setPadding(45,100,45,100);setBackgroundColor(Color.rgb(18,18,24))}
        fun title(str:String,size:Float){box.addView(TextView(this).apply{text=str;textSize=size;setTextColor(Color.WHITE);gravity=Gravity.CENTER})}
        title("TEMPO   •   "+DateFormat.getTimeInstance().format(Date(r.getLong("at"))),18f)
        box.addView(TextClock(this).apply{textSize=58f;setTextColor(Color.rgb(203,190,255))})
        title(r.getString("label"),28f)
        fun control(str:String,z:Boolean,a:Boolean){
            box.addView(Button(this).apply{text=str;textSize=18f;isAllCaps=false;minHeight=(resources.displayMetrics.density*72).toInt()
                background=android.graphics.drawable.GradientDrawable().apply{cornerRadius=64f;setColor(if(z) Color.rgb(203,190,255) else Color.rgb(54,53,66))}
                setTextColor(if(z) Color.BLACK else Color.WHITE)
                setOnClickListener{RingService.active?.finishRing(r.token(),z,a,false)}},LinearLayout.LayoutParams(-1,-2).apply{topMargin=24})
        }
        val can=r.getInt("count")<s.getInt("limit")
        if(can)control("Snooze "+s.getInt("snooze")+" min",true,store().getBoolean("all",false))
        val all=store().getBoolean("all",false)
        control("Dismiss everywhere",false,true)
        if(can)control(if(all)"Snooze here" else "Snooze everywhere",true,!all)
        setContentView(ScrollView(this).apply{isFillViewport=true;addView(box)})
    }
}
