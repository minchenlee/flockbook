# Flockbook for the Herdr app, in one line on Windows (published as the release asset install.ps1):
#   powershell -c "irm https://github.com/minchenlee/flockbook/releases/latest/download/install.ps1 | iex"
#   powershell -c "& ([scriptblock]::Create((irm .../install.ps1))) --dry-run"   (arguments go to `flockbook-modfeed install`)
# The Windows side of install-from-release.sh: it downloads the helpers (flockbook-modfeed) and SHA256SUMS from the
# same release, stops if a sum does not match, then runs the Windows helper with
# `install --helper <it> --remote <the helpers for other machines>`. Nothing runs before every sum matches.
# FLOCKBOOK_RELEASE_URL picks another release folder (a URL, or file:///path for a test).
# Windows PowerShell 5.1 and PowerShell 7. It throws instead of `exit`, which would close the person's shell.

# All in one function, called on the last line: a download cut short runs nothing.
function Install-Flockbook {
  $ErrorActionPreference = 'Stop'
  $base = if ($env:FLOCKBOOK_RELEASE_URL) { $env:FLOCKBOOK_RELEASE_URL } else { 'https://github.com/minchenlee/flockbook/releases/latest/download' }
  $targets = 'universal-apple-darwin', 'x86_64-unknown-linux-musl', 'aarch64-unknown-linux-musl'
  # Windows on ARM runs the x86_64 helper too.
  if (-not [Environment]::Is64BitOperatingSystem) { throw 'STOP: there is no helper for 32-bit Windows.' }

  # Windows PowerShell 5.1 may not offer TLS 1.2 by itself, and GitHub needs it.
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
  $web = New-Object Net.WebClient
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('flockbook-install-' + [Guid]::NewGuid().ToString('N'))
  $remote = Join-Path $tmp 'remote'
  New-Item -ItemType Directory -Path $remote | Out-Null
  try {
    $fetch = {
      param($name, $to)
      try { $web.DownloadFile("$base/$name", $to) } catch { throw "STOP: cannot download $base/$name. Nothing was installed." }
    }
    Write-Host "Downloading the Flockbook helpers from $base"
    & $fetch 'SHA256SUMS' "$tmp\SHA256SUMS"
    $sums = [IO.File]::ReadAllLines("$tmp\SHA256SUMS")
    # Downloads one helper, checks it, and gives back its sum.
    $helper = {
      param($name, $to)
      $lines = @($sums | Where-Object { ($_ -split '\s+\*?', 2)[1] -ceq $name })
      if ($lines.Count -ne 1) { throw "STOP: SHA256SUMS has $($lines.Count) lines for $name (want exactly one). Nothing was installed." }
      $want = ($lines[0] -split '\s+')[0]
      & $fetch $name $to
      $have = (Get-FileHash -Algorithm SHA256 -LiteralPath $to).Hash.ToLowerInvariant()
      if ($have -ne $want) { throw "STOP: $name does not match SHA256SUMS (got $have, want $want). Nothing was installed." }
      $have
    }

    $exe = "$tmp\flockbook-modfeed.exe"
    & $helper 'flockbook-modfeed-x86_64-pc-windows-msvc.exe' $exe | Out-Null
    $list = ''
    foreach ($t in $targets) {
      New-Item -ItemType Directory -Path "$remote\$t" | Out-Null
      $list += "$(& $helper "flockbook-modfeed-$t" "$remote\$t\flockbook-modfeed")  $t/flockbook-modfeed`n"
    }
    [IO.File]::WriteAllText("$remote\SHA256SUMS", $list)

    & $exe install --helper $exe --remote $remote @args
    $code = $LASTEXITCODE
  } finally {
    $web.Dispose()
    Remove-Item -Recurse -Force -LiteralPath $tmp -ErrorAction SilentlyContinue
  }
  if ($code -ne 0) { throw "STOP: flockbook-modfeed install ended with exit code $code (see above)." }
}

Install-Flockbook @args
