# Explicit interactive Windows test, outside of CI. This script talks only
# to the MousePulse instance that it started. No global input is generated.
[CmdletBinding()]
param(
    [string]$Exe = "$PSScriptRoot/../target/release/mousepulse.exe",
    [switch]$Measure,
    [switch]$ExpectNoLogi,
    [ValidateRange(10,3600)][int]$Seconds = 60
)
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot "../target/smoke-$([guid]::NewGuid())"
[void][IO.Directory]::CreateDirectory($root)
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PulseTest {
    delegate bool EnumProc(IntPtr hwnd,IntPtr state);
    [DllImport("user32.dll")] static extern bool EnumThreadWindows(uint threadId,EnumProc callback,IntPtr data);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr w,System.Text.StringBuilder text,int max);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w,out int pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr w);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr w,uint attribute,out uint value,uint size);
    public static void CheckCorners(IntPtr w) {
        // Windows 11 DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND.
        uint value;
        int status=DwmGetWindowAttribute(w,33,out value,4);
        if(status!=0 || value!=2)throw new Exception($"DWM corner preference: HRESULT {status:X8}, value {value}");
    }
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w,out Rect rect);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr w,uint msg,IntPtr wp,IntPtr lp,uint flags,uint timeout,out IntPtr ret);
    [DllImport("user32.dll")] static extern bool PostThreadMessageW(uint thread,uint msg,IntPtr wp,IntPtr lp);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern uint RegisterWindowMessage(string name);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref Identifier i,out Rect rect);
    [StructLayout(LayoutKind.Sequential)] struct Identifier { public uint n; public IntPtr w; public uint id; public Guid guid; }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int l,t,r,b; }
    public static bool Tray(IntPtr w){
        var i=new Identifier(){n=(uint)Marshal.SizeOf(typeof(Identifier)),w=w,id=1};
        Rect r;
        return Shell_NotifyIconGetRect(ref i,out r)>=0;
    }
    public static IntPtr Find(int pid,string name) {
        var result=IntPtr.Zero;
        var text=new System.Text.StringBuilder(128);
        foreach(System.Diagnostics.ProcessThread thread in System.Diagnostics.Process.GetProcessById(pid).Threads){
            EnumThreadWindows((uint)thread.Id,(w,s)=>{
                int id;
                GetWindowThreadProcessId(w,out id);
                if(pid==id && GetClassName(w,text,128)>0 && text.ToString()==name)result=w;
                return true;
            },IntPtr.Zero);
        }
        return result;
    }
    public static void Send(IntPtr w,uint msg,int wp,int lp) {
        IntPtr result;
        if(SendMessageTimeoutW(w,msg,(IntPtr)wp,(IntPtr)lp,2,5000,out result)==IntPtr.Zero)throw new Exception("MousePulse timed out");
    }
    public static void Exit(IntPtr w,int pid){
        int id;
        uint thread=GetWindowThreadProcessId(w,out id);
        if(pid==id)PostThreadMessageW(thread,18,IntPtr.Zero,IntPtr.Zero);
    }
    public static int Width(IntPtr w){
        return Size(w,true);
    }
    public static int Size(IntPtr w,bool width){
        var saved=SetThreadDpiAwarenessContext((IntPtr)(-4));
        Rect r;
        GetClientRect(w,out r);
        SetThreadDpiAwarenessContext(saved);
        return (int)Math.Round((width?r.r:r.b)*96.0/GetDpiForWindow(w));
    }
    public static void Click(IntPtr w,int x,int y){
        double scale=GetDpiForWindow(w)/96.0;
        int xy=(int)(x*scale)+((int)(y*scale)<<16);
        Send(w,513,1,xy);
        Send(w,514,0,xy);
    }
}
'@
$start = [Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Exe).Path)
$start.UseShellExecute = $false
$start.Environment['LOCALAPPDATA'] = [IO.Path]::GetFullPath($root)
$class = 'MousePulse'
if (!$Measure) {
    $start.Arguments = '--demo'
    $class = 'MousePulseDemo'
}
$proc = [Diagnostics.Process]::Start($start)
$window = [IntPtr]::Zero
try {
    foreach ($attempt in 1..60) {
        if ($proc.HasExited) { throw 'Process exited early, check for an existing instance' }
        $window = [PulseTest]::Find($proc.Id, $class)
        if ($window -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 100
    }
    if ($window -eq [IntPtr]::Zero) { throw "Window not found, $($proc.MainWindowTitle)" }
    Start-Sleep -Seconds 3
    Write-Output "MousePulse PID $($proc.Id), DPI $([PulseTest]::GetDpiForWindow($window)), tray rectangle available $([PulseTest]::Tray($window))"
    if ($Measure) {
        if ([PulseTest]::IsWindowVisible($window)) { throw 'Unexpected visible window' }
        [PulseTest]::Send($window,32769,0,1024)
        if (![PulseTest]::IsWindowVisible($window)) { throw 'Panel failed to open' }
        Start-Sleep -Milliseconds 700
        [PulseTest]::Send($window,256,27,0)
        if ([PulseTest]::IsWindowVisible($window)) { throw 'Panel remained open' }
        Start-Sleep -Seconds 2
        $filter = "IDProcess=$($proc.Id)"
        $baseline = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $filter
        $proc.Refresh()
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $before = $proc.TotalProcessorTime
        Start-Sleep -Seconds $Seconds
        $proc.Refresh()
        $elapsed = $clock.Elapsed.TotalSeconds
        $cpu = ($proc.TotalProcessorTime - $before).TotalSeconds * 100 / $elapsed
        $end = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $filter
        if (!$baseline -or !$end) { throw 'Process counters unavailable' }
        Write-Output "Wall seconds $elapsed. CPU % of one logical CPU $cpu. Private working set bytes $($baseline.WorkingSetPrivate) -> $($end.WorkingSetPrivate). Private commit bytes $($proc.PrivateMemorySize64)"
    } else {
        if (![PulseTest]::IsWindowVisible($window) -or [PulseTest]::Width($window) -ne 360) { throw "Demo panel width $([PulseTest]::Width($window))" }
        [PulseTest]::CheckCorners($window)
        $panelHeight = [PulseTest]::Size($window,$false)
        $hasLogi = $false
        if (!$ExpectNoLogi) {
            foreach ($id in 'ProgramFiles','ProgramFilesX86') {
                $folder = [Environment]::GetFolderPath($id)
                if ($folder -and (Test-Path -LiteralPath (Join-Path $folder 'LogiOptionsPlus/logioptionsplus.exe') -PathType Leaf)) { $hasLogi = $true }
            }
        }
        [PulseTest]::Click($window,75,120)
        $extra = if ($hasLogi) { 36 } else { 0 }
        if (![PulseTest]::IsWindowVisible($window) -or [PulseTest]::Size($window,$false) -ne ($panelHeight + $extra)) { throw 'Unexpected mouse photo action' }
        [PulseTest]::Click($window,330,26)
        if ([PulseTest]::Width($window) -ne 470) { throw 'Gear action failed' }
        [PulseTest]::Click($window,274,90)
        [PulseTest]::CheckCorners($window)
        [PulseTest]::Click($window,401,90)
        [PulseTest]::Click($window,400,177)
        [PulseTest]::CheckCorners($window)
        [PulseTest]::Click($window,300,209)
        if ([PulseTest]::Width($window) -ne 400) { throw 'Idle dialog failed' }
        [PulseTest]::CheckCorners($window)
        [PulseTest]::Send($window,256,27,0)
        if ([PulseTest]::Width($window) -ne 470) { throw 'Cancel failed' }
        $offset = if ($hasLogi) { 42 } else { 0 }
        if ([PulseTest]::Size($window,$false) -ne (450 + $offset)) { throw 'Unexpected General rows' }
        if ($hasLogi) { [PulseTest]::Click($window,422,377) }
        # Optional rows above these two commands change their positions.
        foreach ($row in 377,419) {
            [PulseTest]::Click($window,300,($row + $offset))
            if ([PulseTest]::Width($window) -ne 400) { throw 'Expected confirmation dialog' }
            [PulseTest]::Send($window,256,27,0)
        }
        Write-Output "Photo and General checks passed. Options+ present: $hasLogi"
        [PulseTest]::Click($window,32,28)
        [PulseTest]::Click($window,150,228)
        [PulseTest]::Send($window,258,65,0)
        [PulseTest]::Send($window,256,27,0)
        if (![PulseTest]::IsWindowVisible($window)) { throw 'Search failed' }
        [PulseTest]::Send($window,256,27,0)
        if ([PulseTest]::IsWindowVisible($window)) { throw 'Escape failed' }
        [PulseTest]::Send($window,[PulseTest]::RegisterWindowMessage('TaskbarCreated'),0,0)
        Start-Sleep -Milliseconds 400
        [PulseTest]::Send($window,32769,0,1024)
        if (![PulseTest]::IsWindowVisible($window) -or [PulseTest]::Width($window) -ne 360) { throw 'Tray callback failed' }
        [PulseTest]::Click($window,75,120)
        if (![PulseTest]::IsWindowVisible($window) -or [PulseTest]::Size($window,$false) -ne $panelHeight) { throw 'Disabled mouse photo is still clickable' }
        [PulseTest]::Send($window,32769,0,123)
        if ([PulseTest]::Width($window) -ne 280) { throw 'Tray menu failed' }
        [PulseTest]::CheckCorners($window)
        if (Test-Path -LiteralPath "$root/MousePulse") { throw 'Demo touched history' }
        Write-Output "Demo passed. Tray rectangle after simulated TaskbarCreated $([PulseTest]::Tray($window))"
    }
} finally {
    if ($window -ne [IntPtr]::Zero) { [PulseTest]::Exit($window,$proc.Id) }
    if (!$proc.WaitForExit(3000)) { $proc.Kill() }
}
Write-Output "Exit code $($proc.ExitCode). Isolated test directory $root"
if ($proc.ExitCode -ne 0) { throw 'Unclean exit' }
