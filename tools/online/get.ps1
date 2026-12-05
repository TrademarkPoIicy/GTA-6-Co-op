# GTA 6 Co-op: the one-line install for Windows (PowerShell).
#
#   irm https://raw.githubusercontent.com/TrademarkPoIicy/GTA-6-Co-op/main/tools/online/get.ps1 | iex
#
# puts the app (SixM.exe, the part it puts into the running game, and the
# small program that moves saves) into %LOCALAPPDATA%\SixM, and makes an icon
# on the desktop: "GTA 6 Co-op". (The files and the folder keep the name the
# project went by for a day, SixM.)
# Nothing else is put on the PC: no service, no registry entries, no start-up
# item. To take it away again: the same line with remove.ps1 in place of
# get.ps1.
#
# The project was called "The Beginning of 6M" before, and its app 6M: an
# install of that name (in %LOCALAPPDATA%\6M) is replaced by this one, and the
# answers it kept carry over.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$repo = 'TrademarkPoIicy/GTA-6-Co-op'
$latest = "https://github.com/$repo/releases/latest/download"
$dest = Join-Path $env:LOCALAPPDATA 'SixM'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
New-Item -ItemType Directory -Force -Path $dest | Out-Null

Write-Host "GTA 6 Co-op: getting the app into $dest"
$zip = Join-Path $dest 'SixM-windows.zip'
Invoke-WebRequest -UseBasicParsing -Uri "$latest/SixM-windows.zip" -OutFile $zip
try {
    # The zip holds a folder, SixM, with the app's files.
    Expand-Archive -Force -Path $zip -DestinationPath $dest
} catch {
    Write-Host 'GTA 6 Co-op: the files could not be replaced. Close its window and run this again.'
    throw
}
Remove-Item $zip

# An install from before the project's new name (the app 6M, in
# %LOCALAPPDATA%\6M): the answers it kept (among them where the game's saves
# are) carry over, and it goes. Not while its program runs (its window, or
# the watcher it leaves behind while a game runs, which looks after the
# player's saves) or while a game has its part in it: then it is left until
# the game is closed.
$before = Join-Path $env:LOCALAPPDATA '6M'
$beforeApp = Join-Path $before '6M'
$beforeLeft = $false
if (Test-Path $beforeApp) {
    $kept = Join-Path $beforeApp '6m.txt'
    $keep = Join-Path $dest 'SixM\sixm.txt'
    if ((Test-Path $kept) -and -not (Test-Path $keep)) { Copy-Item $kept $keep }
    $busy = $false
    if (Get-Process -Name '6M' -ErrorAction SilentlyContinue) { $busy = $true }
    # The part it put into a running game is a file that cannot be removed
    # while that game runs: that tells whether one does.
    $loaded = Join-Path $beforeApp 'sixm_hook.loaded.dll'
    if ((-not $busy) -and (Test-Path $loaded)) {
        try { Remove-Item $loaded -ErrorAction Stop } catch { $busy = $true }
    }
    if ($busy) {
        $beforeLeft = $true
    } else {
        try {
            Remove-Item -Recurse -Force $before
            Write-Host "GTA 6 Co-op: the earlier install (6M, in $before) is replaced by this one"
        } catch {
            $beforeLeft = $true
        }
    }
}

# The icon: two players, linked (an original drawing, kept here as text).
$icon = Join-Path $dest 'SixM.ico'
$drawing = @'
AAABAAIAMDAAAAEAIACoJQAAJgAAACAgAAABACAAqBAAAM4lAAAoAAAAMAAAAGAAAAABACAAAAAAAAAkAADDDgAAww4AAAAAAAAAAAAAAAAAABwQCwAcEAsA
GxALABsPCw8bDwtbGg8LsRoPC+UaDwv6Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoP
C/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L/xoPC/8aDwv/Gg8L+hoPC+UbDwuyGw8LXBsPCw8bEAsAHBALABwQCwAAAAAA
HRAMABwQCwAbEAwAGxALNxsQC7QbEAv2GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQ
C/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL/xsQC/8bEAv/GxAL9hsQC7UbEAs4
GxAMABwQCwAcEAsAHQ8MABwRDAAcEAxNHBAM4BwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQ
DP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/HBAM/xwQDP8cEAz/
HBAM/xwQDP8cEAzgHBAMTh0RDQAcEAsAHRAMAB0QDDgdEAzgHRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0Q
DP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/
HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM4B0QDDgdEAwAHhEMDx0RDLQdEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0R
DP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/
HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDP8dEQz/HREM/x0RDLQdEQwPHhEMXB4RDPYeEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4R
DP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/
HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDPYeEQxcHxENsh8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8R
DP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/
HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQz/HxEM/x8RDP8fEQ2xIBIN5SASDf8gEg3/IBIN/yAS
Df8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/x8RDf8eEQ3/HhEN/x4RDf8eEQ3/HxIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/
IBIN/yASDf8gEg3/HxIM/x8SC/8fEgv/HxIL/x8SDP8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3lIBIN+iAS
Df8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8fEQ3/HxEN/y0dEf84JxT/OSgV/zkoFP80IxP/JRYO/x4QDP8gEg3/IBIN/yASDf8gEg3/
IBIN/yASDf8gEg3/IBIN/x8SCv8iEhL/KhQj/ywUKf8sFCn/LBQn/yYTG/8gEgz/IBIL/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN/yAS
Df8gEg36IRMN/yETDf8hEw3/IRMN/yETDf8hEw3/IRMN/yETDf8hEw3/IRMN/x8RDP81JBP/h2ws/8OhPv/WskT/17NF/9ezRP/QrUL/q4w3/1pFHv8jFA3/
IRIN/yETDf8hEw3/IRMN/yETDf8hEwz/IhMP/z0YTv9kH6n/diLT/3kj2/95I9v/eCPZ/28hxP9SG4D/KxQk/yASC/8hEw3/IRMN/yETDf8hEw3/IRMN/yET
Df8hEw3/IRMN/yETDf8hEw3/IhMN/yITDf8iEw3/IhMN/yITDf8iEw3/IhMN/yITDf8iEw3/IBIN/zspFf+4lzv/8cpM//PLTf/yy03/8spM//LKTP/yy03/
9MxN/+K9SP91XCb/IhMN/yITDf8iEw3/IhMN/yITDf8iEw7/Shpr/34k6P+HJfv/hiX5/4Yl+f+GJfn/hiX5/4Yl+v+GJfn/aiC3/y4VKf8hEwv/IhMN/yIT
Df8iEw3/IhMN/yITDf8iEw3/IhMN/yITDf8iEw3/IxMO/yMTDv8jEw7/IxMO/yMTDv8jEw7/IxMO/yMTDv8iEw7/JRUP/5t+Mv/zzE3/8MlM//DJTP/wyUz/
8MlM//DJTP/wyUz/8MlM//LLTf/duEb/TTkb/yERDf8jEw7/IxMO/yITC/83Fz7/fCPh/4Yl+f+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hiX6/1wd
lv8kExH/IxMO/yMTDv8jEw7/IxMO/yMTDv8jEw7/IxMO/yMTDv8jEw7/IxQO/yMUDv8jFA7/IxQO/yMUDv8jFA7/IxQO/yMUDv8hEg3/Qi8X/9q1Rf/yykz/
8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/zzE3/kXQv/yESDf8gEg3/IBIN/yITDP9YHYv/hiX6/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul
9/+FJff/hiX5/3oj3f8yFjD/IhQM/yMUDv8jFA7/IxQO/yMUDv8jFA7/IxQO/yMUDv8jFA7/JBQO/yQUDv8kFA7/JBQO/yQUDv8kFA7/JBQO/yQUDv8hEQ3/
WkQe/+rDSv/wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/zzE3/nH8y/xwQDP8hGg7/IRoO/xwPDP9cHZn/hiX6/4Ul9/+FJff/hSX3/4Ul
9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ik8P8+GEz/IxQK/yQUDv8kFA7/JBQO/yQUDv8kFA7/JBQO/yQUDv8kFA7/JRQO/yUUDv8lFA7/JRQO/yUUDv8lFA7/
JRQO/yUUDv8iEQ3/X0gg/+zFS//wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//HKTP/YtEX/QzMY/0BOGv96rTL/eq0y/0FQGf8vEzn/eSPd/4Yl
+f+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ml8v9AGVH/IxQK/yUUDv8lFA7/JRQO/yUUDv8lFA7/JRQO/yUUDv8lFA7/JhUP/yYVD/8mFQ//
JhUP/yYVD/8mFQ//JhUP/yYVD/8iEg7/X0gg/+zFS//wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//PMTf+qizf/KCQQ/4G4NP+a4T7/muE+/4G4
NP8nIhP/Yh2q/4cl+/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ml8v9BGlH/JBUL/yYVD/8mFQ//JhUP/yYVD/8mFQ//JhUP/yYVD/8mFQ//
JhUP/yYVD/8mFQ//JhUP/yYVD/8mFQ//JhUP/yYVD/8jEg7/YEgg/+zFS//wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//TMTf+jhTX/KSgR/4fC
N/+Z3z7/md8+/4fCN/8pJxL/Xhyj/4cl+/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ml8v9BGlH/JRUL/yYVD/8mFQ//JhUP/yYVD/8mFQ//
JhUP/yYVD/8mFQ//JxYP/ycWD/8nFg//JxYP/ycWD/8nFg//JxYP/ycWD/8kEw7/YUkg/+zFS//wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//LL
Tf/MqUH/MyYT/1RvIv+Nyzn/jcs5/1RwIf8nFCb/cyHP/4Yl+f+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ml8v9CGlH/JhUL/ycWD/8nFg//
JxYP/ycWD/8nFg//JxYP/ycWD/8nFg//KBYP/ygWD/8oFg//KBYP/ygWD/8oFg//KBYP/ygWD/8lEw7/YUkg/+zFS//wyUz/8MlM//DJTP/wyUz/8MlM//DJ
TP/wyUz/8MlM//DJTP/wyUz/jHEt/x4UDP8wMxT/MDMU/x4UDf9TG4j/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ml8v9CGlH/
JhYL/ygWD/8oFg//KBYP/ygWD/8oFg//KBYP/ygWD/8oFg//KRYP/ykWD/8pFg//KRYP/ykWD/8pFg//KRYP/ykWD/8mFA7/V0Ae/+fBSf/xykz/8MlM//DJ
TP/wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/0zE3/q4w3/ycWD/8hEQ3/IREN/yYUEP9lIKj/hyX7/4Ul9/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJff/
hSX4/4Ek7P8+GkX/JxYM/ykWD/8pFg//KRYP/ykWD/8pFg//KRYP/ykWD/8pFg//KRcQ/ykXEP8pFxD/KRcQ/ykXEP8pFxD/KRcQ/ykXEP8oFhD/OycV/8uo
Qf/zy03/8MlM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//DJTP/wyEz/fWEp/ycVD/8qFxD/KhcQ/ygXDf9QHHH/hST3/4Ul9/+FJff/hSX3/4Ul9/+FJff/
hSX3/4Ul9/+FJff/hiX6/3QizP8xGCT/KRcP/ykXEP8pFxD/KRcQ/ykXEP8pFxD/KRcQ/ykXEP8pFxD/KhcQ/yoXEP8qFxD/KhcQ/yoXEP8qFxD/KhcQ/yoX
EP8qFxD/KRYQ/3peKP/rxUv/8spM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//TNTf/KrkH/QC0X/ycTD/8pFA//KRQP/ygUDv82HSj/eDDF/4cm+/+FJff/
hSX3/4Ul9/+FJff/hSX3/4Ul9/+GJfn/gyXx/08dbf8qFw7/KhcQ/yoXEP8qFxD/KhcQ/yoXEP8qFxD/KhcQ/yoXEP8qFxD/KxcQ/ysXEP8rFxD/KxcQ/ysX
EP8rFxD/KxcQ/ysXEP8rFxD/KhcQ/zAcEv+Iayz/4LpH//LLTf/zzE3/9MxN//TMTf/zzE3/7cZL/8arQP+XuTn/cZkt/1NhIf9ERRr/REUa/1NhIf9ymiz/
g5tZ/3YxwP+DJPT/hiX7/4cl+/+HJfv/hyX7/4Yl+v99JOT/VR59/y0YFv8rFw//KxcQ/ysXEP8rFxD/KxcQ/ysXEP8rFxD/KxcQ/ysXEP8rFxD/LBgQ/ywY
EP8sGBD/LBgQ/ywYEP8sGBD/LBgQ/ywYEP8sGBD/LBgQ/ysXEP8tGRH/VT0d/4ptLf+hgjT/o4Q1/6OENf+aezL/cVcl/z0pFf9APxn/ZoIo/32sMv+DtzX/
g7c1/32sMv9mgin/QkEX/zQcI/9MHGL/Xh+S/2Ignf9iIJ3/YSCa/1cef/8+G0D/LBgS/ysYD/8sGBD/LBgQ/ywYEP8sGBD/LBgQ/ywYEP8sGBD/LBgQ/ywY
EP8sGBD/LBgR/ywYEf8sGBH/LBgR/ywYEf8sGBH/LBgR/ywYEf8sGBH/LBgR/ywYEf8sGBH/KhUQ/ycUD/8uGhL/NiEU/zMeE/8qFhD/KBQP/ysXEf8rFhD/
LBcR/zEiE/84LRb/OC0W/zEhE/8sFxH/KxYQ/ywYEP8qGAv/KxgO/y8YGf8xGR3/LRgT/yoYC/8rGA7/LBgR/ywYEf8sGBH/LBgR/ywYEf8sGBH/LBgR/ywY
Ef8sGBH/LBgR/ywYEf8sGBH/LRkR/y0ZEf8tGRH/LRkR/y0ZEf8tGRH/LRkR/y0ZEf8tGRH/LRkR/y0ZEf8sGBH/NB8T/29UJf+ujjj/x6RA/7+dPf+TdTD/
SzQa/ywXEf8tGRH/LRkR/y0YEf8sFxH/LBcR/y0YEf8tGRH/LRkR/ywZD/87GzX/Wx+K/28ivf9yIsb/ZyGq/0sdX/8wGRn/LRkQ/y0ZEf8tGRH/LRkR/y0Z
Ef8tGRH/LRkR/y0ZEf8tGRH/LRkR/y0ZEf8tGRH/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LhkR/y0YEf83IRT/nH0y/+vESv/zzE3/
88tN//PMTf/zy03/0K1C/19FIP8sFxD/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LRkP/0QcSv93I9L/hiX6/4Yl+v+GJfr/hyX7/4Ml8f9fIJT/Mhoc/y4Z
EP8uGRH/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LxkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/LxkR/y0YEf+BZCr/
7sdL//HKTP/wyUz/8MlM//DJTP/wyUz/88xN/8mlQP9DLBf/LRgR/y8ZEf8vGRH/LxkR/y8ZEf8uGQ//OBop/3Qjyf+GJfv/hSX3/4Ul9/+FJff/hSX3/4Ul
+P+EJfX/Ux5z/y4ZD/8vGRH/LxkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/LxoS/y8aEv8vGhL/LxoS/y8aEv8vGhL/LxoS/y8aEv8vGhL/
LhkR/z0mFv/IpUD/88tN//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM/+/ITP96Xij/LRcR/y8aEv8vGhL/LxoS/y8aEv8uGg7/UR5r/4Ul9v+FJff/hSX3/4Ul
9/+FJff/hSX3/4Ul9/+GJfr/cyPH/zUbIv8vGhH/LxoS/y8aEv8vGhL/LxoS/y8aEv8vGhL/LxoS/y8aEv8vGhL/MBoS/zAaEv8wGhL/MBoS/zAaEv8wGhL/
MBoS/zAaEv8wGhL/LhgR/1E4HP/hu0f/8cpM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//PMTf+efjP/LxkS/zAaEv8wGhL/MBoS/zAaEv8wGhD/YSCW/4Yl
+/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJfj/fiTk/z8cOf8vGhD/MBoS/zAaEv8wGhL/MBoS/zAaEv8wGhL/MBoS/zAaEv8wGhL/MRoS/zEaEv8xGhL/
MRoS/zEaEv8xGhL/MRoS/zEaEv8xGhL/LxgR/1I4HP/hu0f/8cpM//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM//PMTf+efjP/MBkS/zEaEv8xGhL/MRoS/zEa
Ev8wGhD/YSCW/4Yl+/+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJfj/fiTk/z8cOf8wGhD/MRoS/zEaEv8xGhL/MRoS/zEaEv8xGhL/MRoS/zEaEv8xGhL/
MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MRoS/z8nFv/JpUD/88tN//DJTP/wyUz/8MlM//DJTP/wyUz/8MlM/+/ITP98Xyn/LxgR/zIb
Ev8yGxL/MhsS/zIbEv8wGw//Uh9r/4Ul9v+FJff/hSX3/4Ul9/+FJff/hSX3/4Ul9/+GJfr/dCPI/zccIv8xGxH/MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/
MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MhsS/zEaEv+EZiv/7sdL//HKTP/wyUz/8MlM//DJTP/wyUz/88xN/8qm
QP9GLRj/MRoS/zIbEv8yGxL/MhsS/zIbEv8yGxH/Oxwr/3Qjyf+GJfv/hSX3/4Ul9/+FJff/hSX3/4Ul+P+EJfX/Vh90/zIbEf8yGxL/MhsS/zIbEv8yGxL/
MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/MxwT/zIbE/88JBb/n34z/+vFSv/zzE3/8stN//PM
Tf/yy03/0q1D/2NHIf8yGhL/MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/MhwR/0geTP94JNL/hiX6/4Yl+v+GJfr/hiX7/4Ml8f9iIZX/Nxwe/zMcEv8zHBP/
MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/NBwT/zQcE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/8zGxP/OiIV/3RX
Jv+xjzn/yKVA/8GePv+XdzH/UTcc/zMbE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/80HBP/NBwT/zMcEf9BHTf/XyGL/3Ejvv90I8f/aiKr/1AfYf83HBv/
MxwS/zQcE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/80HBP/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUc
E/81HBP/NBwT/zIaEv84HxT/PyYW/zwjFf80GxP/MxsS/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUcE/80HBH/NBwS/zgcHP85HR//
NhwX/zQcEP80HBL/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NRwT/zUcE/81HBP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUd
E/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NRwT/zUcE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/
NR0T/zUdEv81HRL/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/NR0T/zUdE/81HRP/Nh0U/zYdFP82HRT/Nh0U/zYd
FP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/
Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nh0U/zYdFP82HRT/Nx0U/zcd
FP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/
Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcd
FP83HRT/OB4U+jgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/
OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zge
FP84HhT/OB4U/zgeFP84HhT6OB4U5TgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/
OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zge
FP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhTlOR8UsjkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/
OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkf
Ff85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxX/OR8V/zkfFf85HxWxOh8VXDofFfY6HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/
Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zof
Ff86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFfY6HxVcOx8VDzsfFbU7HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/
Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsf
Ff87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFf87HxX/Ox8V/zsfFbU6HxUPOyAVADsgFTg7IBXgOyAV/zsgFf87IBX/
OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsg
Ff87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV4TsgFTg7IBUAPCAVADwgFQA8IBVO
PCAV4DwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwg
Ff88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBX/PCAV/zwgFf88IBXhPCAVTjsfFQA8IBYA
PCAVADwgFQA9IBYAPSAWOD0gFrQ9IBb2PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0g
Fv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW/z0gFv89IBb/PSAW9j0gFrU9IBY4
PSAVADwgFQA8IBUAAAAAADwgFQA8IBUAPSAWAD0hFg89IRZbPiEWsT4hFuU+IRb6PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4h
Fv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW/z4hFv8+IRb/PiEW+j4hFuY+IRay
PSEWXD0hFhA9IBYAPCAWADwgFgAAAAAAgAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAAAAAAQAAKAAAACAAAABAAAAAAQAgAAAAAAAAEAAAww4AAMMOAAAAAAAAAAAAABsR
DgAcEAwAGxALGhsPC4EbDwvXGw8L+RsPC/8bDwv/Gw8L/xsPC/8bDwv/Gw8L/xsPC/8bDwv/Gw8L/xsPC/8bDwv/Gw8L/xsPC/8bDwv/Gw8L/xsPC/8bDwv/
Gw8L/xsPC/8bDwv/Gw8L+RsPC9gbDwuBGxALGhwQDAAcEA8AHBAMABwQDCscEAy9HBAL/RwQC/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQ
C/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQC/8cEAv/HBAL/xwQC/4cEAy+HBAMKxwQDAAdEQwaHRAMvh0QDP8dEAz/
HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0QDP8dEAz/HRAM/x0Q
DP8dEAz/HRAM/x0QDP8dEAy+HREMGh4RDIEeEQz+HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/
HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP8eEQz/HhEM/x4RDP4eEQyBHxIN1x8RDf8fEQ3/HxEN/x8RDf8fEQ3/HxEN/x8S
Df8fEQz/HhAM/x0QDP8eEAz/HxEM/x8SDf8fEQ3/HxEN/x8RDf8fEQ3/HxEN/x8RDP8eEQv/HhEL/x4RC/8fEQz/HxEN/x8RDf8fEQ3/HxEN/x8RDf8fEQ3/
HxEN/x8SDdcgEg35IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/HhAM/yYXD/82JRT/OSgV/zYlFP8mFw//HhAM/yASDf8gEg3/IBIN/yASDf8fEgv/IxMU/ysU
Jv8sFCn/KxQm/yMTFP8fEgv/IBIN/yASDf8gEg3/IBIN/yASDf8gEg3/IBIN+SETDf8hEw3/IRMN/yETDf8hEw3/IRMN/yASDf9NORr/ro84/9SwQ//Ys0X/
1LBD/66OOP9NORr/IBIN/yETDf8hEw3/IRMM/zYWPv9lH6z/dyLX/3kj2/93Itf/ZR+s/zYXPv8hEwz/IRMN/yETDf8hEw3/IRMN/yETDf8hEw3/IhMO/yIT
Dv8iEw7/IhMO/yITDv8hEg3/PSsW/8qnQP/0zU3/8stN//LKTP/yy03/9M1N/8qnQP89Kxb/IRIN/yITDP8vFSz/cyLM/4cl/P+GJfn/hiX5/4Yl+f+HJfz/
cyLM/y8VLP8iEwz/IhMO/yITDv8iEw7/IhMO/yITDv8kFA7/JBQO/yQUDv8kFA7/JBQO/yARDf92XSf/8cpM//DJTP/wyUz/8MlM//DJTP/wyUz/8cpM/3Na
Jv8bDQv/HA8I/0kZav+GJfj/hSX3/4Ul9/+FJff/hSX3/4Ul9/+FJfj/Sxts/yIUCv8kFA7/JBQO/yQUDv8kFA7/JBQO/yUUDv8lFA7/JRQO/yUUDv8lFA7/
IhIN/4puLf/zzE3/8MlM//DJTP/wyUz/8MlM//HKTP/fukf/Vkke/1JtIv9TbiD/PCFI/3wj5f+GJfj/hSX3/4Ul9/+FJff/hSX3/4Yl+v9VHYL/IxQL/yUU
Dv8lFA7/JRQO/yUUDv8lFA7/JhUP/yYVD/8mFQ//JhUP/yYVD/8jEg7/i28t//PMTf/wyUz/8MlM//DJTP/wyUz/88xN/7iXO/9JVx3/lts9/5fcPP9GUiP/
aBy7/4cl+v+FJff/hSX3/4Ul9/+FJff/hiX6/1Udg/8kFQz/JhUP/yYVD/8mFQ//JhUP/yYVD/8nFg//JxYP/ycWD/8nFg//JxYP/yQTDv+Mby7/88xN//DJ
TP/wyUz/8MlM//DJTP/yy03/yKVA/0dKG/+BuTT/gboz/z06LP9wH8z/hiX6/4Ul9/+FJff/hSX3/4Ul9/+GJfr/Vh2D/yYVDP8nFg//JxYP/ycWD/8nFg//
JxYP/ygWD/8oFg//KBYP/ygWD/8oFg//JRMO/4puLf/zzE3/8MlM//DJTP/wyUz/8MlM//DJTP/uyEz/clsm/ygmEf8qKA7/SBpq/4Ql9f+FJff/hSX3/4Ul
9/+FJff/hSX3/4Yl+v9WHYH/JxYM/ygWD/8oFg//KBYP/ygWD/8oFg//KRcQ/ykXEP8pFxD/KRcQ/ykXEP8mFA//blQl/+7HS//wyUz/8MlM//DJTP/wyUz/
8MlM/+3FS/9tUyT/JBEO/yUUC/9IGmD/gyP0/4Ul9/+FJff/hSX3/4Ul9/+FJff/hCX1/0kcX/8oFgz/KRcQ/ykXEP8pFxD/KRcQ/ykXEP8qFxD/KhcQ/yoX
EP8qFxD/KhcQ/ykWEP84IxT/s5I5//LLTf/zzE3/88xN//PMTf/yy03/x7dC/0xIHf8vIBL/LyAR/0U9KP99Rrj/hiX5/4cl+/+GJfv/hyX7/4Yl+f9pIa//
MRgg/yoXD/8qFxD/KhcQ/yoXEP8qFxD/KhcQ/ysYEP8rGBD/KxgQ/ysYEP8rGBD/LBgQ/yoXEP8+KRb/iWwt/7GQOf+1lDr/sZA5/4lsLf9cXiL/aosr/22O
K/9tjiv/a40p/1JPM/9WHn7/aSGt/2ohsv9pIa3/Vh5+/zQZJv8rGA//LBgQ/ysYEP8rGBD/KxgQ/ysYEP8rGBD/LRgR/y0YEf8tGBH/LRgR/y0YEf8tGBH/
LRgR/ysWEP8tGRH/UDgc/2ZMIv9QOBz/LRkR/yoVEP8wHxL/OS4W/zkuFv8wHxL/KxYO/y0YEf89Gjv/RhxU/z0aO/8tGBH/LBgP/y0YEf8tGBH/LRgR/y0Y
Ef8tGBH/LRgR/y0YEf8uGRH/LhkR/y4ZEf8uGRH/LhkR/y4ZEf8tGBH/NSAT/5FzL//euEb/68RK/924Rv+Rcy//NSAT/y0YEf8tGBH/LRgR/y0ZEP8xGRr/
Wh+H/30k4f+DJfH/fSTh/1ofh/8xGRr/LRkQ/y4ZEf8uGRH/LhkR/y4ZEf8uGRH/LhkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/LxkR/y0XEf94XCf/7cZL//LK
TP/wyUz/8spN/+3GS/94XCf/LRcQ/y8ZEf8vGRH/LhkO/08eaP+EJfT/hiX5/4Ul9/+GJfn/hCX0/08eaP8uGQ7/LxkR/y8ZEf8vGRH/LxkR/y8ZEf8vGRH/
MBoS/zAaEv8wGhL/MBoS/zAaEv8wGhL/MhwT/7COOf/0zE3/8MlM//DJTP/wyUz/9MxN/6+OOP8yHBP/MBoS/zAaEv8xGhT/aCGq/4cl+/+FJff/hSX3/4Ul
9/+HJfv/aCGq/zEaFP8wGhL/MBoS/zAaEv8wGhL/MBoS/zAaEv8xGhL/MRoS/zEaEv8xGhL/MRoS/zEaEv8zHBP/sI85//TMTf/wyUz/8MlM//DJTP/0zE3/
sI44/zMcE/8xGhL/MRoS/zIbFP9pIqr/hyX7/4Ul9/+FJff/hSX3/4cl+/9pIar/MhsU/zEaEv8xGhL/MRoS/zEaEv8xGhL/MRoS/zIbEv8yGxL/MhsS/zIb
Ev8yGxL/MhsS/zAZEv96XSj/7cZL//LKTP/wyUz/8spM/+3GS/96XSj/MBkS/zIbEv8yGxL/MRsQ/1Ifaf+EJfT/hiX5/4Ul9/+GJfn/hCX0/1Ifaf8xGw//
MhsS/zIbEv8yGxL/MhsS/zIbEv8yGxL/MxwT/zMcE/8zHBP/MxwT/zMcE/8zHBP/MxsT/zsiFf+UdTD/3rlH/+vFS//euUf/lHUw/zsjFf8zGxP/MxwT/zMc
E/8zHBL/Nxwc/10hiP99JOL/gyXx/30k4v9dIYj/Nxwc/zMcEv8zHBP/MxwT/zMcE/8zHBP/MxwT/zMcE/80HBP/NBwT/zQcE/80HBP/NBwT/zQcE/81HBP/
NBsT/zceFP9UOR3/Z0si/1Q5Hf83HhT/NBsT/zUcE/80HBP/NBwT/zUcE/80HBL/NRwW/0IeOf9KH1H/Qh45/zUcFv80HBL/NRwT/zQcE/80HBP/NBwT/zQc
E/80HBP/NBwT/zYdE/82HRP/Nh0T/zYdE/82HRP/Nh0T/zYdE/82HRP/NR0T/zQbE/8zGhL/NBsT/zUdE/82HRP/Nh0T/zYdE/82HRP/Nh0T/zYdE/81HRP/
NR0R/zQdEP81HRH/NR0T/zYdE/82HRP/Nh0T/zYdE/82HRP/Nh0T/zYdE/82HRP/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcd
FP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP83HRT/Nx0U/zcdFP84HhT5
OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U/zge
FP84HhT/OB4U/zgeFP84HhT/OB4U/zgeFP84HhT/OB4U+TkeFNc5HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/
OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HxT/OR8U/zkfFP85HhTXOh8VgTofFf46HxX/Oh8V/zof
Ff86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/Oh8V/zofFf86HxX/
Oh8V/zofFf86HxX/Oh8V/jofFYE7HxUaOyAVvjsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsg
Ff87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBX/OyAV/zsgFf87IBW+Ox8VGjwfFQA8IBUrPCAVvjwgFv48IBb/PCAW/zwgFv88IBb/
PCAW/zwgFv88IBb/PCAW/zwgFv88IBb/PCAW/zwgFv88IBb/PCAW/zwgFv88IBb/PCAW/zwgFv88IBb/PCAW/zwgFv88IBb/PCAW/zwgFv88IBX+PCAVvjwg
FSs8IBUAPCAVADwgFQA9IBYaPSEWgT0hFtc9IRb5PSEW/z0hFv89IRb/PSEW/z0hFv89IRb/PSEW/z0hFv89IRb/PSEW/z0hFv89IRb/PSEW/z0hFv89IRb/
PSEW/z0hFv89IRb/PSEW/z0hFv89IRb5PSEW2D0hFoE9IBYaPCAVADwgEwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA
AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==
'@
[IO.File]::WriteAllBytes($icon, [Convert]::FromBase64String(($drawing -replace '\s', '')))

# The icon on the desktop.
$desktop = [Environment]::GetFolderPath('Desktop')
$shell = New-Object -ComObject WScript.Shell
# The icons of the project's earlier name.
Remove-Item (Join-Path $desktop '6M test player.lnk') -ErrorAction SilentlyContinue
Remove-Item (Join-Path $desktop 'The Beginning of 6M.lnk') -ErrorAction SilentlyContinue
Remove-Item (Join-Path $desktop 'SixM.lnk') -ErrorAction SilentlyContinue
$icons = @(
    @{ Name = 'GTA 6 Co-op'; Target = (Join-Path $dest 'SixM\SixM.exe'); About = 'Start your game first, then this: it attaches to the running game and hosts or joins a session.' }
)
foreach ($one in $icons) {
    $link = $shell.CreateShortcut((Join-Path $desktop ($one.Name + '.lnk')))
    $link.TargetPath = $one.Target
    $link.WorkingDirectory = Split-Path $one.Target
    $link.IconLocation = $icon
    $link.Description = $one.About
    $link.Save()
}

Write-Host ''
Write-Host 'GTA 6 Co-op: installed. On your desktop:'
Write-Host '    "GTA 6 Co-op": start your game, load into the world, then open it.'
Write-Host "    The files are in $dest."
Write-Host '    The app changes the running game''s code to attach: save first.'
if ($beforeLeft) {
    Write-Host "    The earlier install (6M, in $before) is left while it or a game runs:"
    Write-Host '    close the game and run this line again, and it goes.'
}
