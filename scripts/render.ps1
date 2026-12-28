$ErrorActionPreference='Stop'
New-Item -ItemType Directory -Force tests/visual | Out-Null
foreach ($size in '360x800','1280x720','412x915','800x600','1920x1080') {
 foreach($scene in 'keypad-undo','keypad','idle','picker','edit','timers','timer-grid','timer-overtime','timer-finished','alarms','watch','settings','ring','light') {
    $out="tests/visual/$scene-$size"
    $params=@('--snap',"$out.png",'--tree',"$out.json",'--size',$size,'--scale',$(if($size -eq '412x915'){'2'}else{'1'}))
    $params+=@('--scene',$scene)
    & target/debug/tempo.exe @params | Out-Host
    if ($LASTEXITCODE) { throw "render failed $out" }
 }
}
