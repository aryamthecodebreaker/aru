$ErrorActionPreference = "Stop"
$pub = "CN=Lab"; $o = "C:\lab"; mkdir $o -Force | Out-Null
$cert = New-SelfSignedCertificate -Type Custom -Subject $pub -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
Export-Certificate -Cert $cert -FilePath "$o/t.cer" | Out-Null
Import-Certificate -FilePath "$o/t.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$bin = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName -Descending)[0].DirectoryName
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
"Session: $((Get-Process -Id $PID).SessionId) $(whoami)"
$winmd = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\UnionMetadata\10*\Windows.winmd" | Sort-Object FullName -Descending)[0].FullName
$fw = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$refs = "/r:$winmd", "/r:$fw\System.Runtime.dll", "/r:$fw\System.Runtime.WindowsRuntime.dll", "/r:$fw\System.Runtime.InteropServices.WindowsRuntime.dll"
function Pack($v, $ver) {
  $s = "$o\$v-$ver"; mkdir "$s\Assets" -Force | Out-Null
  (Get-Content packaging/store/lab/lab.cs -Raw).Replace("= VARIANT", "= `"$v`"").Replace("= VERSION", "= $($ver.Split('.')[2])") | Set-Content "$s.cs"
  & $csc /nologo /target:winexe $refs /out:$s\aru.exe "$s.cs" | Out-Host
  Copy-Item src-tauri/icons/Square44x44Logo.png, src-tauri/icons/Square150x150Logo.png, src-tauri/icons/StoreLogo.png "$s\Assets"
  $x = (Get-Content packaging/AppxManifest.xml -Raw).Replace("{{IDENTITY_NAME}}", "Lab.$v").Replace("{{PUBLISHER}}", $pub).Replace("{{PUBLISHER_DISPLAY_NAME}}", "Lab").Replace("{{VERSION}}", $ver)
  $x = $x.Replace('Alias="aru.exe"', "Alias=`"lab-$v.exe`"")
  $x | Set-Content "$s\AppxManifest.xml" -Encoding utf8
  & $bin\makeappx.exe pack /o /d $s /p "$s.msix" | Out-Null
  & $bin\signtool.exe sign /fd SHA256 /sha1 $cert.Thumbprint "$s.msix" | Out-Null
  "$s.msix"
}
$vs = "cmd-in", "cmd-out", "event-in", "event-out", "self-event-out", "cmd-out-gone"
foreach ($v in $vs) { Pack $v "1.0.2.0" | Out-Null; Add-AppxPackage (Pack $v "1.0.1.0"); $p = Get-AppxPackage "Lab.$v"; Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!Aru" }
Start-Sleep 75
foreach ($v in "cmd-in", "cmd-out", "event-in", "event-out") { "$(Get-Date -f HH:mm:ss.fff) updating $v"; try { Add-AppxPackage "$o\$v-1.0.2.0.msix" -ForceTargetApplicationShutdown } catch { "$v : $_" }; "$(Get-Date -f HH:mm:ss.fff) done" }
"$(Get-Date -f HH:mm:ss.fff) removing"; Get-AppxPackage Lab.cmd-out-gone | Remove-AppxPackage; "$(Get-Date -f HH:mm:ss.fff) removed"
Start-Sleep 40
foreach ($v in $vs) { "=== $v"; Get-Content "$o\$v.log" }
Get-AppxPackage Lab.* | ForEach-Object { "$($_.PackageFullName)" }
"FOLDERS"; Get-ChildItem "$env:ProgramFiles\WindowsApps" -Filter "Lab.*" -ErrorAction SilentlyContinue | ForEach-Object Name
