# The installer of a new app, as people use it: installed, built again, updated, an older one refused,
# and removed. It changes the computer it runs on, so weekly.yml runs it on one of GitHub.
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot\..").Path
$work = Join-Path ([IO.Path]::GetTempPath()) "uxide-installer"
Remove-Item -Recurse -Force $work -ErrorAction Ignore
New-Item -ItemType Directory $work | Out-Null

# With a space and a letter that not every code page has.
$name = "Zoë's Notes ż"
$id = "com.example.installer"
$folder = "$env:LOCALAPPDATA\Programs\$name"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$name.lnk"
$data = "$env:LOCALAPPDATA\$id\Data"

Push-Location $root
cargo build -p uxide-cli --locked
$uxide = "$root\target\debug\uxide.exe"
& $uxide new "$work\my-app"
Set-Location "$work\my-app"
cargo add -q uxide --path $root
# Only the installer matters here, and this is much faster.
$env:CARGO_PROFILE_RELEASE_LTO = "off"
$env:CARGO_PROFILE_RELEASE_OPT_LEVEL = "0"

function Build-App($version, $file) {
    $text = (Get-Content uxide.toml -Raw) -replace '(?m)^name = .*$', "name = `"$name`""
    $text = $text -replace '(?m)^id = .*$', "id = `"$id`"" -replace '(?m)^version = .*$', "version = `"$version`""
    $text = $text -replace '(?m)^(#\s*)?(scheme|platforms) = .*$', ''
    $text = $text -replace '(?m)^\[app\]\s*$', "[app]`nscheme = `"installertest`"`nplatforms = [`"windows`"]"
    [IO.File]::WriteAllText("$PWD\uxide.toml", $text)
    & $uxide build windows
    Copy-Item (Get-ChildItem target\uxide\my-app\windows-release\*.msi) "$work\$file"
}
function Invoke-Installer($action, $file, $look = "/qn", $expected = 0) {
    $log = "$work\msi.log"
    $run = Start-Process msiexec -ArgumentList $action, "`"$work\$file`"", $look, "/l*v", "`"$log`"" -Wait -PassThru
    if ($run.ExitCode -ne $expected) { Get-Content $log -Tail 80; throw "msiexec $action $file ended with $($run.ExitCode)" }
}
# The list in the settings of Windows is made of these places. An administrator, as on the computers
# of GitHub, gets the entry in another one than other people.
function Get-Listed {
    $places = "HKCU:\Software", "HKLM:\Software", "HKLM:\Software\WOW6432Node"
    $entries = Get-ChildItem ($places | ForEach-Object { "$_\Microsoft\Windows\CurrentVersion\Uninstall" }) -ErrorAction Ignore
    @($entries | Get-ItemProperty | Where-Object { $_.PSObject.Properties["DisplayName"] -and $_.DisplayName -eq $name })
}
function Assert($what, $is) { if (-not $is) { throw "not so: $what" }; "ok: $what" }
function Get-Hash($file) { (Get-FileHash $file).Hash }

Build-App "1.0.0" "first.msi"
Add-Content src\lib.rs "`n#[unsafe(no_mangle)]`npub extern `"C`" fn built_again() -> u32 { 7 }"
Build-App "1.0.0" "again.msi"
Build-App "1.1.0" "newer.msi"
$last = Get-Hash (Get-ChildItem target\uxide\my-app\windows-release\*\*.exe)

New-Item -ItemType Directory -Force $data | Out-Null
Set-Content "$data\entries.txt" "of the user"

Invoke-Installer /i first.msi /qb
Assert "the program is there" (Test-Path "$folder\$name.exe")
Assert "it is in the Start menu" (Test-Path $link)
Assert "Windows lists it once, with its version" ((Get-Listed).Count -eq 1 -and (Get-Listed)[0].DisplayVersion -eq "1.0.0")
$command = (Get-Item "HKCU:\Software\Classes\installertest\shell\open\command").GetValue("")
Assert "links open it" ($command -eq "`"$folder\$name.exe`" `"%1`"")
for ($i = 0; $i -lt 50 -and -not ($runs = Get-Process | Where-Object Path -eq "$folder\$name.exe"); $i++) { Start-Sleep -Milliseconds 200 }
Assert "it has started" $runs
$runs | Stop-Process -Force
$runs | Wait-Process -ErrorAction Ignore

Invoke-Installer /i again.msi
Assert "the same version, built again, takes its place" ((Get-Listed).Count -eq 1 -and (Test-Path "$folder\$name.exe"))
Invoke-Installer /i newer.msi
Assert "a newer version takes its place" ((Get-Listed).Count -eq 1 -and (Get-Listed)[0].DisplayVersion -eq "1.1.0")
Assert "it is the program that was built" ((Get-Hash "$folder\$name.exe") -eq $last)
Assert "nothing has started by itself" (-not (Get-Process | Where-Object Path -eq "$folder\$name.exe"))
# 1603: the installation has ended with a mistake.
Invoke-Installer /i first.msi /qn 1603
Assert "an older version changes nothing" ((Get-Listed)[0].DisplayVersion -eq "1.1.0" -and (Test-Path "$folder\$name.exe"))

Invoke-Installer /x newer.msi
Assert "Windows does not list it any more" ((Get-Listed).Count -eq 0)
Assert "its folder is gone" (-not (Test-Path $folder))
Assert "the Start menu is clean" (-not (Test-Path $link))
Assert "its links are gone" (-not (Test-Path "HKCU:\Software\Classes\installertest"))
Assert "what the user has written stays" (Test-Path "$data\entries.txt")

# Once more with the rights of other people. `runas` does not wait, and takes one plain word.
function Invoke-AsUser($action) {
    Set-Content "$work\run.cmd" "msiexec $action `"$work\newer.msi`" /qn /l*v `"$work\user.log`"`r`n> `"$work\code.txt`" echo %ERRORLEVEL%"
    Remove-Item "$work\code.txt" -ErrorAction Ignore
    runas /trustlevel:0x20000 "$env:ComSpec /c $work\run.cmd"
    for ($i = 0; $i -lt 300 -and -not (Get-Content "$work\code.txt" -ErrorAction Ignore); $i++) { Start-Sleep -Milliseconds 200 }
    $code = Get-Content "$work\code.txt" -ErrorAction Ignore
    if ("$code".Trim() -ne "0") { Get-Content "$work\user.log" -Tail 80; throw "msiexec $action ended with $code" }
}
# Windows Server, which GitHub has, lets only an administrator install. Windows 11 lets everybody.
$policy = "HKLM:\Software\Policies\Microsoft\Windows\Installer"
New-Item -Force $policy | Out-Null
Set-ItemProperty $policy DisableMSI 0 -Type DWord
Invoke-AsUser /i
Assert "it had no more rights than others" (-not (Select-String "Adding Privileged property" "$work\user.log"))
Assert "it is there without an administrator" ((Test-Path "$folder\$name.exe") -and (Test-Path $link))
# Asks the Windows Installer: 2 is for this user alone, 4 would be for everybody.
$installer = New-Object -ComObject WindowsInstaller.Installer
"Places: " + ((Get-Listed | ForEach-Object PSPath) -join "; ")
$code = (Get-Listed)[0].PSChildName
foreach ($context in 1, 2, 4) {
    $found = $installer.GetType().InvokeMember("ProductsEx", "GetProperty", $null, $installer, @($code, "", $context))
    "Context ${context}: " + $found.GetType().InvokeMember("Count", "GetProperty", $null, $found, @())
}
Assert "it is in the list of this user" ((Get-Listed).Count -eq 1 -and (Get-Listed)[0].PSPath -like "*HKEY_CURRENT_USER*")
Invoke-AsUser /x
Assert "it is gone without an administrator" ((Get-Listed).Count -eq 0 -and -not (Test-Path $folder))
Pop-Location
"The installer for Windows is fine."
