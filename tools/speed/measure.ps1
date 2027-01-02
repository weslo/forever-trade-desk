# Measures a release build against the speed targets in docs/plans/forever-trade-desk/REQUIREMENTS.md.
#
#   cargo build --release
#   powershell -ExecutionPolicy Bypass -File tools/speed/measure.ps1
#
# It takes about a minute. The app runs on a second desktop that Windows never shows, so nothing pops up over what
# you're doing, and your mouse doesn't change the numbers. It gets a made-up game with three accounts to watch and 90
# days of prices, and a folder of its own, so it reads and changes nothing of yours.
param(
    [string]$Program = "$PSScriptRoot/../../target/release/forever-trade-desk.exe",
    [int]$Starts = 20,
    [int]$IdleSeconds = 20
)
$ErrorActionPreference = 'Stop'
$Program = (Resolve-Path $Program).Path

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class HiddenDesktop {
    const string Name = "forever-trade-desk-measure";
    const uint AllAccess = 0x10000000;
    const int CloseMessage = 0x10;
    static readonly IntPtr desktop = CreateDesktop(Name, IntPtr.Zero, IntPtr.Zero, 0, AllAccess, IntPtr.Zero);

    public static int Start(string program) {
        var startup = new StartupInfo { Size = Marshal.SizeOf(typeof(StartupInfo)), Desktop = Name };
        ProcessInfo process;
        if (desktop == IntPtr.Zero || !CreateProcess(program, null, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref startup, out process))
            throw new Win32Exception();
        CloseHandle(process.Thread);
        CloseHandle(process.Process);
        return process.ProcessId;
    }

    // The app has other windows that never show anything. The title tells them apart.
    public static IntPtr FindVisible(string title) {
        var found = IntPtr.Zero;
        EnumDesktopWindows(desktop, (window, _) => {
            var text = new StringBuilder(100);
            GetWindowText(window, text, text.Capacity);
            if (IsWindowVisible(window) && text.ToString() == title) found = window;
            return found == IntPtr.Zero;
        }, IntPtr.Zero);
        return found;
    }

    public static void Close(IntPtr window) { PostMessage(window, CloseMessage, IntPtr.Zero, IntPtr.Zero); }

    // How long a program has kept the processor busy. Windows counts its time in steps of 16 ms, but every cycle.
    public static ulong Cycles(IntPtr process) {
        ulong cycles;
        if (!QueryProcessCycleTime(process, out cycles)) throw new Win32Exception();
        return cycles;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo {
        public int Size;
        public string Reserved, Desktop, Title;
        public int X, Y, Width, Height, Columns, Rows, Fill, Flags;
        public short Show, Reserved2;
        public IntPtr Reserved3, Input, Output, Error;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInfo { public IntPtr Process, Thread; public int ProcessId, ThreadId; }

    delegate bool Visit(IntPtr window, IntPtr extra);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool CreateProcess(string program, StringBuilder arguments, IntPtr processSecurity, IntPtr threadSecurity, bool inherit, int flags, IntPtr environment, string folder, ref StartupInfo startup, out ProcessInfo process);
    [DllImport("kernel32.dll")]
    static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool QueryProcessCycleTime(IntPtr process, out ulong cycles);
    [DllImport("user32.dll")]
    static extern bool EnumDesktopWindows(IntPtr desktop, Visit visit, IntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
    [DllImport("user32.dll")]
    static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")]
    static extern bool PostMessage(IntPtr window, int message, IntPtr a, IntPtr b);
    [DllImport("winmm.dll")]
    public static extern uint timeBeginPeriod(uint milliseconds);
}
'@

# A field in Battle.net's list, which is in protobuf: its number, its size and its bytes
function Get-Field([int]$Number, [byte[]]$Bytes) {
    $size = if ($Bytes.Length -lt 128) { $Bytes.Length } else { ($Bytes.Length % 128 + 128), ($Bytes.Length -shr 7) }
    [byte[]](@($Number * 8 + 2) + $size + $Bytes)
}

# How ForeverTrading writes a number
function Get-Base36([long]$Number) {
    $digits = ''
    do {
        $digits = '0123456789abcdefghijklmnopqrstuvwxyz'[$Number % 36] + $digits
        $Number = [math]::Floor($Number / 36)
    } while ($Number)
    $digits
}

# What ForeverTrading saves after 90 days with the prices of 7,700 items. Every 30th item has the same ones.
function Get-Prices {
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $today = [math]::Floor(($now - 1577836800) / 86400)
    $minute = Get-Base36 ([math]::Floor(($now - 1704067200) / 60))
    $days, $last = @(), @()
    foreach ($kind in 1..30) {
        $records = foreach ($day in ($today - 89)..$today) {
            $price = Get-Base36 (10000 * $kind + $day * $kind * 37 % 3000)
            "$(Get-Base36 $day),$price,$price,$price,$price,$(Get-Base36 (100 + $day * $kind % 50)),3k"
        }
        $days += $records[0..88] -join ';'
        $last += "$($records[89]),$minute"
    }
    $items = 0..7699
    'ForeverTradingDB = {', '["realms"] = {', '["eu-normal-Alliance"] = {'
    '["days"] = {', $items.ForEach({ "[$($_ + 2589)] = `"$($days[$_ % 30])`"," }), '},'
    '["today"] = {', $items.ForEach({ "[$($_ + 2589)] = `"$($last[$_ % 30])`"," }), '},'
    "[`"meta`"] = {", "[`"lastFull`"] = $now,", '},', '},', '},'
    '["names"] = {', '["enUS"] = {', $items.ForEach({ "[$($_ + 2589)] = `"Made-up Item $_`"," }), '},', '},', '}'
}

$folder = Join-Path ([IO.Path]::GetTempPath()) "forever-trade-desk-measure-$PID"
$text = [Text.Encoding]::UTF8
foreach ($account in '1#1', '2#1', '3#1') {
    $saved = "$folder/World of Warcraft/_forever_/WTF/Account/$account/SavedVariables"
    New-Item -ItemType Directory $saved | Out-Null
    $lines = if ($account -eq '1#1') { Get-Prices | ForEach-Object { $_ } } else { 'ForeverTradingDB = {', '}' }
    [IO.File]::WriteAllText("$saved/ForeverTrading.lua", "`r`n$($lines -join "`r`n")`r`n")
}
New-Item -ItemType Directory "$folder/Battle.net/Agent" | Out-Null
$game = (Get-Field 2 $text.GetBytes('wowf')) + (Get-Field 3 (Get-Field 1 $text.GetBytes("$folder/World of Warcraft")))
[IO.File]::WriteAllBytes("$folder/Battle.net/Agent/product.db", (Get-Field 1 $game))

# eframe shows the window once the first frame is painted, so a visible window is a usable one. Each look for it locks
# the list of windows, which the graphics driver needs too. Without the pause, the app took 70 ms longer.
function Open-App {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = $script:running = [Diagnostics.Process]::GetProcessById([HiddenDesktop]::Start($Program))
    while (($window = [HiddenDesktop]::FindVisible('Forever Trade Desk')) -eq 0) {
        if ($app.HasExited) { throw "The app closed before its window opened." }
        if ($clock.Elapsed.TotalSeconds -gt 20) { throw "The window never opened." }
        [Threading.Thread]::Sleep(1)
    }
    $app | Add-Member @{ StartMs = $clock.Elapsed.TotalMilliseconds; Window = $window } -PassThru
}

function Close-App($app) {
    [HiddenDesktop]::Close($app.Window)
    if (-not $app.WaitForExit(5000)) { throw "The window didn't close." }
}

# Otherwise a pause of 1 ms takes 16, as it always does with Start-Sleep
[HiddenDesktop]::timeBeginPeriod(1) | Out-Null

$own = $env:ProgramData, $env:LOCALAPPDATA
try {
    $env:ProgramData = $env:LOCALAPPDATA = $folder
    $first = Open-App
    # It reads the prices behind its window
    do {
        $before = [HiddenDesktop]::Cycles($first.Handle)
        Start-Sleep -Milliseconds 500
    } while ([HiddenDesktop]::Cycles($first.Handle) - $before -gt 100000000)
    Close-App $first
    $times = @(1..$Starts | ForEach-Object {
            $app = Open-App
            Start-Sleep -Milliseconds 300
            Close-App $app
            $app.StartMs
        } | Sort-Object)

    $app = Open-App
    Start-Sleep -Seconds 5
    $before = [HiddenDesktop]::Cycles($app.Handle)
    Start-Sleep -Seconds $IdleSeconds
    $cycles = [HiddenDesktop]::Cycles($app.Handle) - $before
    $cpu = $cycles / @(Get-CimInstance Win32_Processor)[0].MaxClockSpeed / 1000
    $app.Refresh()
    $private = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess = $($app.Id)").WorkingSetPrivate
    $reserved = $app.PrivateMemorySize64
    Close-App $app
} finally {
    $env:ProgramData, $env:LOCALAPPDATA = $own
    # Nobody could see it or close it there
    if ($running -and -not $running.HasExited) { $running.Kill(); $running.WaitForExit() }
    $size = (Get-Item "$folder/Forever Trade Desk/forever-trade-desk.db" -ErrorAction Ignore).Length
    Remove-Item -Recurse -Force $folder
}
if ($size -lt 10MB) { throw "The app didn't save the made-up prices." }

"Start, first time:      {0:N0} ms" -f $first.StartMs
"Start, middle of {0}:    {1:N0} ms (fastest {2:N0}, slowest {3:N0})" -f $Starts, $times[[math]::Floor($Starts / 2)], $times[0], $times[-1]
"CPU while idle:         {0:N0} ms in {1} seconds ({2:N2}% of one core)" -f $cpu, $IdleSeconds, ($cpu / $IdleSeconds / 10)
"Memory in Task Manager: {0:N1} MB" -f ($private / 1MB)
"Memory reserved:        {0:N1} MB" -f ($reserved / 1MB)
"Program size:           {0:N1} MB" -f ((Get-Item $Program).Length / 1MB)
