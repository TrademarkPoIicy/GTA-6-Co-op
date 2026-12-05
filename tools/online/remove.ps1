# The Beginning of 6M: the one-line uninstall for Windows (PowerShell).
#
#   irm https://raw.githubusercontent.com/TrademarkPoIicy/The-Beginning-of-6M/main/tools/online/remove.ps1 | iex
#
# takes away what the one-line install put there, and only that: the folder
# %LOCALAPPDATA%\6M and the two icons on the desktop. The game, its layer and
# its saves are left alone. If another player's story is in place of your own
# saves, your own are put back first (the game must be closed for that).
$ErrorActionPreference = 'Stop'
$dest = Join-Path $env:LOCALAPPDATA '6M'
$app = Join-Path $dest '6M'
if (-not (Test-Path $dest)) {
    Write-Host "6M: nothing at $dest"
} else {
    # Whose story is in place of the player's own saves, if one is.
    $tool = Join-Path $app '6M-saves.exe'
    $answers = Join-Path $app '6m.txt'
    $saves = ''
    if (Test-Path $answers) {
        $line = Get-Content $answers | Where-Object { $_ -like 'saves=*' } | Select-Object -Last 1
        if ($line) { $saves = $line.Substring(6) }
    }
    if ($saves -and (Test-Path $saves) -and (Test-Path $tool)) {
        $status = (& $tool status $saves 2>$null | Out-String)
        if ($status -match "in place: (.+)'s story") {
            $whose = $Matches[1]
            # The part 6M put into a running game is a file that cannot be
            # removed while that game runs: that tells whether one does.
            $loaded = Join-Path $app 'sixm_hook.loaded.dll'
            $running = $false
            if (Test-Path $loaded) {
                try { Remove-Item $loaded -ErrorAction Stop } catch { $running = $true }
            }
            if ($running) {
                Write-Host "6M: $whose's story is in place of your own saves, and your game is running."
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
        Write-Host "6M: $dest could not be removed whole: close the 6M window and the game, and run this again."
    }
}
# The icons on the desktop, if they point into that folder.
$desktop = [Environment]::GetFolderPath('Desktop')
$shell = New-Object -ComObject WScript.Shell
foreach ($name in @('The Beginning of 6M', '6M test player')) {
    $file = Join-Path $desktop ($name + '.lnk')
    if (Test-Path $file) {
        $target = $shell.CreateShortcut($file).TargetPath
        if ($target -like "$dest*") {
            Remove-Item $file
            Write-Host "removed $file"
        }
    }
}
Write-Host '6M: uninstalled.'
