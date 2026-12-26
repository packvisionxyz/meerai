param(
  [Parameter(Mandatory = $true)][string]$DistDir,
  [Parameter(Mandatory = $true)][string]$SidecarExe,
  [Parameter(Mandatory = $true)][string]$Version,
  [string]$BridgeDll = ""
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
$FlutterRelease = Join-Path $RootDir "build\windows\x64\runner\Release"
if (-not (Test-Path $FlutterRelease)) {
  throw "Built Flutter Windows release directory not found at $FlutterRelease"
}
if ([string]::IsNullOrWhiteSpace($BridgeDll)) {
  $BridgeDll = Join-Path $RootDir "rust\target\release\meerai_desktop_bridge.dll"
}
if (-not (Test-Path $BridgeDll)) {
  throw "Native bridge DLL not found at $BridgeDll"
}

$StageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("meerai-desktop-stage-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

try {
  Copy-Item -Path (Join-Path $FlutterRelease "*") -Destination $StageDir -Recurse -Force
  Copy-Item -Path $SidecarExe -Destination (Join-Path $StageDir "meerai.exe") -Force
  Copy-Item -Path $BridgeDll -Destination (Join-Path $StageDir "meerai_desktop_bridge.dll") -Force

  $VcRuntimeDlls = @("vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll")
  $MissingRuntime = @($VcRuntimeDlls | Where-Object { -not (Test-Path (Join-Path $StageDir $_)) })
  if ($MissingRuntime.Count -gt 0 -and -not [string]::IsNullOrWhiteSpace($env:VCToolsRedistDir)) {
    $CrtDir = Get-ChildItem (Join-Path $env:VCToolsRedistDir "x64") -Directory -Filter "Microsoft.VC*.CRT" -ErrorAction SilentlyContinue |
      Sort-Object Name -Descending |
      Select-Object -First 1 -ExpandProperty FullName
    if ($CrtDir) {
      foreach ($Dll in $MissingRuntime) {
        $Candidate = Join-Path $CrtDir $Dll
        if (Test-Path $Candidate) {
          Copy-Item -Path $Candidate -Destination (Join-Path $StageDir $Dll) -Force
        }
      }
    }
  }
  $StillMissing = @($VcRuntimeDlls | Where-Object { -not (Test-Path (Join-Path $StageDir $_)) })
  if ($StillMissing.Count -gt 0) {
    Write-Warning ("VC++ runtime DLLs not bundled (" + ($StillMissing -join ", ") + "). Target machines require the Microsoft Visual C++ Redistributable (x64).")
  }

  New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
  $MsiName = "meerai-desktop-x86_64-pc-windows-msvc.msi"
  $MsiPath = Join-Path $DistDir $MsiName

  $WxsPath = Join-Path $PSScriptRoot "meerai.wxs"
  $WixVersion = ($Version -replace '[^0-9.].*$', '')
  if ([string]::IsNullOrWhiteSpace($WixVersion)) { $WixVersion = "0.4.1" }

  wix build $WxsPath -d "StageDir=$StageDir" -d "ProductVersion=$WixVersion" -o $MsiPath
  if ($LASTEXITCODE -ne 0) {
    throw "wix build exited with code $LASTEXITCODE"
  }

  if (-not [string]::IsNullOrWhiteSpace($env:WINDOWS_CERTIFICATE)) {
    $CertPath = Join-Path $StageDir "windows-cert.pfx"
    $TimestampUrl = if ([string]::IsNullOrWhiteSpace($env:WINDOWS_TIMESTAMP_URL)) { "http://timestamp.digicert.com" } else { $env:WINDOWS_TIMESTAMP_URL }
    $Signtool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
      Sort-Object FullName -Descending |
      Select-Object -First 1 -ExpandProperty FullName
    if (-not $Signtool) {
      throw "signtool.exe not found under Windows Kits 10"
    }
    [IO.File]::WriteAllBytes($CertPath, [Convert]::FromBase64String($env:WINDOWS_CERTIFICATE))
    & $Signtool sign /f $CertPath /p $env:WINDOWS_CERTIFICATE_PASSWORD /fd SHA256 /tr $TimestampUrl /td SHA256 $MsiPath
    if ($LASTEXITCODE -ne 0) {
      throw "signtool.exe exited with code $LASTEXITCODE"
    }
  }

  $Hash = (Get-FileHash -Path $MsiPath -Algorithm SHA256).Hash.ToLowerInvariant()
  [IO.File]::WriteAllText("$MsiPath.sha256", "$Hash  $MsiName`n", [Text.Encoding]::ASCII)
  Write-Output "Packaged $MsiPath"
} finally {
  Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $StageDir
}
