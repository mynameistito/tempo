# Interactive, English-language Windows 11 only. Scope every action to the random test label.
# DismissButton is the corner X. Tempo's Dismiss is a VerbButton in the expanded row.
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type @"
using System.Runtime.InteropServices;
public class NCenter {
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,int flags,int extra);
 [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
 public static void Toggle() {keybd_event(0x5b,0,0,0);keybd_event(0x4e,0,0,0);keybd_event(0x4e,0,2,0);keybd_event(0x5b,0,2,0);}
}
"@
$ui=[System.Windows.Automation.AutomationElement]
$t=[System.Windows.Automation.TreeScope]
$marker=$env:TEMPO_MARKER
if ($marker -notmatch '^Tempo test [0-9a-f]{8}$'){ throw 'No test label' }
$ids=(Get-Process ShellExperienceHost,ShellHost -ErrorAction SilentlyContinue).Id
function Get-NotificationRow {
 $front=$ui::FromHandle([NCenter]::GetForegroundWindow())
 if ($front.Current.ProcessId -notin $ids){return}
 $rows=$front.FindAll($t::Descendants,[System.Windows.Automation.PropertyCondition]::new($ui::ControlTypeProperty,[System.Windows.Automation.ControlType]::ListItem))
 foreach ($row in $rows){
   if($row.Current.Name.Contains($marker) -and $row.Current.ClassName -eq 'ListViewItem'){
     $label=$row.FindFirst($t::Descendants,[System.Windows.Automation.PropertyCondition]::new($ui::NameProperty,$marker))
     if($label -and $label.Current.AutomationId -eq 'Content'){return $row}
   }
 }
}
function Get-TempoButtons($row,$name) {
 $row.FindAll($t::Descendants,[System.Windows.Automation.PropertyCondition]::new($ui::AutomationIdProperty,$name))
}
function Invoke-TempoButton($b) {
 if(!$b.Current.IsEnabled -or $b.Current.IsOffscreen){throw 'Control unavailable'}
 $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
$row=Get-NotificationRow
$opened=$false
try{
 for($attempt=0;$attempt -lt 2 -and !$row;$attempt++){
  $front=$ui::FromHandle([NCenter]::GetForegroundWindow())
  if($front.Current.ProcessId -in $ids -and $front.Current.ClassName -eq 'Windows.UI.Core.CoreWindow'){throw 'Another shell panel is already open'}
  [NCenter]::Toggle()
  $opened=$true
  Start-Sleep -Milliseconds 560
  for ($i=0;$i -lt 8 -and !$row;$i++){
   $row=Get-NotificationRow
   if(!$row){Start-Sleep -Milliseconds 200}
  }
 }
 if(!$row){throw 'Test notification not visible'}
 $expand=Get-TempoButtons $row 'ExpandButton'|Where-Object {$_.Current.Name -like '*Expand this notification*'}
 if($expand){Invoke-TempoButton $expand; Start-Sleep -Milliseconds 400}
 $row=Get-NotificationRow
 $verbs=@(Get-TempoButtons $row 'VerbButton')
 $button=@($verbs|Where-Object {$_.Current.Name -ceq 'Dismiss'})
 if($button.Count -ne 1 -or ('+1 minute' -notin $verbs.Current.Name -and 'Snooze' -notin $verbs.Current.Name)){throw 'Unexpected controls'}
 Invoke-TempoButton $button[0]
 'Invoked Windows VerbButton Dismiss on the labelled Tempo alert'
 Start-Sleep -Milliseconds 220
} finally {
 if($opened){
  $front=$ui::FromHandle([NCenter]::GetForegroundWindow())
  if($front.Current.ProcessId -in $ids -and $front.Current.ClassName -eq 'Windows.UI.Core.CoreWindow'){[NCenter]::Toggle()}
 }
}
