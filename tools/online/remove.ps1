# GTA 6 Co-op: the one-line uninstall for Windows (PowerShell).
#
#   irm https://raw.githubusercontent.com/TrademarkPoIicy/GTA-6-Co-op/main/tools/online/remove.ps1 | iex
#
# takes away what the one-line install put there, and only that: the folder
# %LOCALAPPDATA%\SixM and the icon on the desktop; the same for an install
# from before the project's new name (the app 6M, in %LOCALAPPDATA%\6M). The
# game, its layer and its saves are left alone. If another player's story is
# in place of your own saves, your own are put back first (the game must be
# closed for that).
$ErrorActionPreference = 'Stop'
# The installs: this one, and one from before the new name. Each: its
# folder, the app's folder in it, the program that moves saves, the answers
# the app keeps.
$installs = @(
    @{ Folder = (Join-Path $env:LOCALAPPDATA 'SixM'); App = 'SixM'; Tool = 'SixM-saves.exe'; Answers = 'sixm.txt' },
    @{ Folder = (Join-Path $env:LOCALAPPDATA '6M'); App = '6M'; Tool = '6M-saves.exe'; Answers = '6m.txt' }
)
$found = $false
foreach ($one in $installs) {
    $dest = $one.Folder
    if (-not (Test-Path $dest)) { continue }
    $found = $true
    $app = Join-Path $dest $one.App
    # Whose story is in place of the player's own saves, if one is.
    $tool = Join-Path $app $one.Tool
    $answers = Join-Path $app $one.Answers
    $saves = ''
    if (Test-Path $answers) {
        $line = Get-Content $answers | Where-Object { $_ -like 'saves=*' } | Select-Object -Last 1
        if ($line) { $saves = $line.Substring(6) }
    }
    if ($saves -and (Test-Path $saves) -and (Test-Path $tool)) {
        $status = (& $tool status $saves 2>$null | Out-String)
        if ($status -match "in place: (.+)'s story") {
            $whose = $Matches[1]
            # The part the app put into a running game is a file that cannot
            # be removed while that game runs: that tells whether one does.
            $loaded = Join-Path $app 'sixm_hook.loaded.dll'
            $running = $false
            if (Test-Path $loaded) {
                try { Remove-Item $loaded -ErrorAction Stop } catch { $running = $true }
            }
            if ($running) {
                Write-Host "GTA 6 Co-op: $whose's story is in place of your own saves, and your game is running."
                Write-Host '    Close the game (your own saves come back by themselves then), and run this again.'
                Write-Host '    Nothing was removed.'
                return
            }
            & $tool back $saves
        }
    }
    try {
        Remove-Item -Recurse -Force $dest
        Write-Host "removed $dest"
    } catch {
        Write-Host "GTA 6 Co-op: $dest could not be removed whole: close the app's window and the game, and run this again."
    }
}
if (-not $found) {
    Write-Host ('GTA 6 Co-op: nothing at ' + $installs[0].Folder)
}
# The icons on the desktop, if they point into one of those folders.
$desktop = [Environment]::GetFolderPath('Desktop')
$shell = New-Object -ComObject WScript.Shell
foreach ($name in @('GTA 6 Co-op', 'SixM', 'The Beginning of 6M', '6M test player')) {
    $file = Join-Path $desktop ($name + '.lnk')
    if (Test-Path $file) {
        $target = $shell.CreateShortcut($file).TargetPath
        foreach ($one in $installs) {
            if ($target -like ($one.Folder + '\*')) {
                Remove-Item $file
                Write-Host "removed $file"
                break
            }
        }
    }
}
Write-Host 'GTA 6 Co-op: uninstalled.'
