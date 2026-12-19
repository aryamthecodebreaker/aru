# Starts something playing that Windows lists in its media controls (the
# same list Aru's "now playing" reads), with a title, artist and a large
# cover picture, like YouTube or Spotify on a real PC. Used by the soak so
# the media poller runs its "something is playing" path, which an idle CI
# machine never reaches.
#
#   powershell -File scripts/media-session.ps1   (returns once it's playing)
$ErrorActionPreference = "Stop"
$dir = Join-Path $env:RUNNER_TEMP "aru-media"
if (-not $env:RUNNER_TEMP) { $dir = Join-Path $env:TEMP "aru-media" }
New-Item -ItemType Directory -Force $dir | Out-Null

# A 400x400 noisy cover (~0.5 MB PNG), so art that is re-sent shows up.
Add-Type -AssemblyName System.Drawing
$bmp = New-Object System.Drawing.Bitmap 400, 400
$rnd = New-Object System.Random 7
for ($y = 0; $y -lt 400; $y++) { for ($x = 0; $x -lt 400; $x++) { $bmp.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($rnd.Next(256), $rnd.Next(256), $rnd.Next(256))) } }
$bmp.Save((Join-Path $dir "cover.png"), [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()

# 30 s of a quiet tone, looped by the page.
$rate = 22050; $secs = 30; $n = $rate * $secs
$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $ms
$w.Write([Text.Encoding]::ASCII.GetBytes("RIFF")); $w.Write([int](36 + $n * 2)); $w.Write([Text.Encoding]::ASCII.GetBytes("WAVEfmt "))
$w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]$rate); $w.Write([int]($rate * 2)); $w.Write([int16]2); $w.Write([int16]16)
$w.Write([Text.Encoding]::ASCII.GetBytes("data")); $w.Write([int]($n * 2))
for ($i = 0; $i -lt $n; $i++) { $w.Write([int16](800 * [math]::Sin(2 * [math]::PI * 440 * $i / $rate))) }
[IO.File]::WriteAllBytes((Join-Path $dir "tone.wav"), $ms.ToArray())

@"
<!doctype html><title>Aru soak</title>
<audio id=a src="tone.wav" loop autoplay></audio>
<script>
// A new track every 5 s, so Aru re-reads the cover and pops the pill often.
let n = 0;
const next = () => navigator.mediaSession.metadata = new MediaMetadata({ title: 'Soak track ' + (++n), artist: 'Aru CI', album: 'Long run', artwork: [{ src: 'cover.png', sizes: '400x400', type: 'image/png' }] });
next(); setInterval(next, 5000);
document.getElementById('a').play().catch(e => document.title = 'blocked ' + e);
</script>
"@ | Set-Content -Encoding UTF8 (Join-Path $dir "play.html")

$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$chrome = @("$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
$browser = if ($chrome) { $chrome } else { $edge }
if (-not $browser) { throw "no Chrome or Edge on this machine" }
$url = "file:///" + ((Join-Path $dir "play.html") -replace '\\', '/')
Start-Process $browser -ArgumentList "--user-data-dir=$dir\profile", "--no-first-run", "--autoplay-policy=no-user-gesture-required", "--allow-file-access-from-files", "--new-window", $url
Write-Host "playing in $browser"
Start-Sleep 10
