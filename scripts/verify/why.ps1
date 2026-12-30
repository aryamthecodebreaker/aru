# Throwaway: does Microsoft's web installer refuse because of the processor or the rating?
Get-Process WWAHost, UserOOBEBroker -ErrorAction SilentlyContinue | Stop-Process -Force
$pick = @()
foreach ($id in "9PJCL7JTPXL7","9NBLGGH5R558","9PKTQ5699M62","9PB2MZ1ZMB1S","9NT1R1C2HH7J","9NKSQGP7F2NH","9PF4KZ2VN4W9","9NCBCSZSJRSB","9P7KNL5RWT25","9NV4BS3L1H4S","9PLDPG46G47Z","9N3SQK8PDS8G","9NBDXK71NK08","9MZ95KL8MR0L") {
  $c = Invoke-RestMethod "https://displaycatalog.mp.microsoft.com/v7.0/products/${id}?market=US&languages=en-us" -SkipHttpErrorCheck
  if (-not $c.Product) { "$id unknown"; continue }
  $pk = $c.Product.DisplaySkuAvailabilities[0].Sku.Properties.Packages
  $arch = ($pk.Architectures | Sort-Object -Unique) -join ","
  $rate = ($c.Product.MarketProperties[0].ContentRatings | Where-Object RatingSystem -eq "ESRB").RatingId
  $size = [int](($pk.MaxDownloadSizeInBytes | Measure-Object -Maximum).Maximum / 1MB)
  "$id  $($c.Product.LocalizedProperties[0].ProductTitle)  [$arch]  $rate  $size MB  $($pk[0].PackageFormat)"
  if ($id -ne "9PJCL7JTPXL7" -and $size -lt 700) { $pick += [pscustomobject]@{ id = $id; arch = $arch; rate = $rate; name = $c.Product.Properties.PackageIdentityName } }
}
$only = @($pick | Where-Object { $_.arch -notmatch "arm|neutral" } | Select-Object -First 3)
$tests = $only + @($pick | Where-Object { $_.arch -match "arm64" -and $_.rate -and $_.rate -notmatch ":E$" } | Select-Object -First 2)
foreach ($t in $tests) {
  $exe = "$env:RUNNER_TEMP\$($t.id).exe"
  Invoke-WebRequest "https://get.microsoft.com/installer/download/$($t.id)" -OutFile $exe
  $p = Start-Process $exe -PassThru
  $got = $false
  foreach ($i in 1..45) { Start-Sleep 1; if (Get-AppxPackage $t.name) { $got = $true; break }; if ($p.HasExited) { break } }
  "TRY $($t.id) [$($t.arch)] $($t.rate): installed $got, closed $($p.HasExited) code $($p.ExitCode) after $i s"
}
