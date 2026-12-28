$ErrorActionPreference = "Stop"
$pub = "CN=Lab"; $o = "C:\lab"; mkdir $o -Force | Out-Null
$cert = New-SelfSignedCertificate -Type Custom -Subject $pub -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
Export-Certificate -Cert $cert -FilePath "$o/t.cer" | Out-Null
Import-Certificate -FilePath "$o/t.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$bin = (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName -Descending)[0].DirectoryName
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
"Session: $((Get-Process -Id $PID).SessionId) $(whoami)"
function Pack($v, $ver) {
  $s = "$o\$v-$ver"; mkdir "$s\Assets" -Force | Out-Null
  (Get-Content packaging/store/lab/lab.cs -Raw).Replace("VARIANT", "`"$v`"") | Set-Content "$s.cs"
  & $csc /nologo /target:winexe /out:$s\aru.exe "$s.cs" | Out-Host
  Copy-Item src-tauri/icons/Square44x44Logo.png, src-tauri/icons/Square150x150Logo.png, src-tauri/icons/StoreLogo.png "$s\Assets"
  $x = (Get-Content packaging/AppxManifest.xml -Raw).Replace("{{IDENTITY_NAME}}", "Lab.$v").Replace("{{PUBLISHER}}", $pub).Replace("{{PUBLISHER_DISPLAY_NAME}}", "Lab").Replace("{{VERSION}}", $ver)
  $x = $x -replace '(?s)<uap3:Extension Category="windows.appExecutionAlias".*?</uap3:Extension>', ''
  $x | Set-Content "$s\AppxManifest.xml" -Encoding utf8
  & $bin\makeappx.exe pack /o /d $s /p "$s.msix" | Out-Null
  & $bin\signtool.exe sign /fd SHA256 /sha1 $cert.Thumbprint "$s.msix" | Out-Null
  "$s.msix"
}
$vs = "now", "flags0", "patch4", "quit", "quit-flags0", "quit-dog", "dog-flags0", "quit-vis", "quit-noreg"
foreach ($v in $vs) { Add-AppxPackage (Pack $v "1.0.1.0"); $p = Get-AppxPackage "Lab.$v"; Start-Process "shell:AppsFolder\$($p.PackageFamilyName)!Aru" }
Start-Sleep 75
foreach ($v in $vs) { $m = Pack $v "1.0.2.0"; "$(Get-Date -f HH:mm:ss.fff) updating $v"; try { Add-AppxPackage $m -ForceTargetApplicationShutdown } catch { "$v : $_" }; "$(Get-Date -f HH:mm:ss.fff) done" }
Start-Sleep 45
foreach ($v in $vs) { "=== $v"; Get-Content "$o\$v.log" }
"=== events"
Get-WinEvent -LogName Microsoft-Windows-AppXDeploymentServer/Operational -MaxEvents 400 -ErrorAction SilentlyContinue | Where-Object { $_.Message -match 'restart|shut ?down|terminat' } | Select-Object -First 40 | ForEach-Object { "$($_.TimeCreated.ToString('HH:mm:ss')) $($_.Id) $($_.Message)" }
Get-WinEvent -FilterHashtable @{LogName='Application'; ProviderName='Microsoft-Windows-RestartManager'} -MaxEvents 60 -ErrorAction SilentlyContinue | ForEach-Object { "$($_.TimeCreated.ToString('HH:mm:ss')) $($_.Id) $($_.Message)" }
