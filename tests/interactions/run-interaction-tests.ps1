<#
.SYNOPSIS
Pruebas funcionales repetibles de TRACE-006A sobre el ejecutable empaquetado
de Windows, usando solo ventanas sinteticas propias, UIA y datos ficticios.

.DESCRIPTION
No toma capturas del escritorio ni consulta ventanas de otros procesos. Todos
los clics se envian con SendInput tras verificar que el objetivo (o la ventana
sintetica propia esperada) sigue siendo el mismo, conserva su rectangulo y
esta bajo el puntero; si cambia el destino se aborta la entrada.

Escenarios (-Scenario):
  All                Ejecuta todos los escenarios (por defecto).
  Main               Sesion manual completa, pausa con captura pendiente,
                     reanudacion, clics solapados, cierre/exportacion v0.2 y
                     regresion de captura puntual v0.1 con superposicion.
  CloseActive        Cierre de la ventana objetivo durante observacion activa.
  ClosePaused        Cierre de la ventana objetivo durante pausa.
  CaptureRegression  Regresion puntual v0.1 con ventana sintetica superpuesta.

Requisitos: Windows PowerShell 5.1 en STA, .NET Framework 4.x (csc.exe) y el
ejecutable empaquetado src-tauri\target\release\trace.exe.

Ejemplo:
  powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File tests\interactions\run-interaction-tests.ps1
#>
[CmdletBinding()]
param(
    [string]$TraceExe = '',
    [string]$WorkRoot = '',
    [ValidateSet('All', 'Main', 'CloseActive', 'ClosePaused', 'CaptureRegression')]
    [string]$Scenario = 'All'
)

$ErrorActionPreference = 'Stop'

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'Estas pruebas solo se ejecutan en Windows.'
}
if ($PSVersionTable.PSVersion.Major -ge 6) {
    throw 'Ejecuta este script con Windows PowerShell 5.1 (powershell.exe -STA).'
}
if ([Threading.Thread]::CurrentThread.GetApartmentState() -ne [Threading.ApartmentState]::STA) {
    throw 'Ejecuta este script en un hilo STA (powershell.exe -STA).'
}

if ([string]::IsNullOrWhiteSpace($TraceExe)) {
    $TraceExe = Join-Path $PSScriptRoot '..\..\src-tauri\target\release\trace.exe'
}
$tracePath = [IO.Path]::GetFullPath($TraceExe)
if (-not (Test-Path -LiteralPath $tracePath -PathType Leaf)) {
    throw "No existe el ejecutable empaquetado: $tracePath"
}

$syntheticSource = Join-Path $PSScriptRoot 'synthetic-window.cs'
if (-not (Test-Path -LiteralPath $syntheticSource -PathType Leaf)) {
    throw "No existe el codigo fuente de la ventana sintetica: $syntheticSource"
}

$cscCandidates = @(
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'),
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe')
)
$csc = $cscCandidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $csc) {
    throw 'No se encontro csc.exe de .NET Framework 4.x para compilar la ventana sintetica.'
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public sealed class VisibleRectInfo
{
    public int Left;
    public int Top;
    public int Width;
    public int Height;

    public override string ToString()
    {
        return string.Format("{0},{1} {2}x{3}", Left, Top, Width, Height);
    }
}

public static class InteractionWinNative
{
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct MOUSEINPUT
    {
        public int dx;
        public int dy;
        public uint mouseData;
        public uint dwFlags;
        public uint time;
        public IntPtr dwExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct INPUT
    {
        public uint type;
        public MOUSEINPUT mi;
    }

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumProc proc, IntPtr lparam);

    [DllImport("user32.dll")]
    private static extern bool EnumChildWindows(IntPtr parent, EnumProc proc, IntPtr lparam);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr hwnd, StringBuilder sb, int n);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextW(IntPtr hwnd, StringBuilder sb, int n);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetWindowTextLengthW(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out RECT value, int size);

    [DllImport("user32.dll")]
    public static extern bool IsWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    public static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(POINT point);

    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")]
    private static extern IntPtr GetWindowLongPtr64(IntPtr hwnd, int index);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int cmd);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool BringWindowToTop(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool AttachThreadInput(uint attach, uint attachTo, bool value);

    [DllImport("user32.dll")]
    private static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    private static extern bool GetCursorPos(out POINT point);

    [DllImport("user32.dll", EntryPoint = "ClipCursor")]
    private static extern bool ClipCursorRect(ref RECT rect);

    [DllImport("user32.dll", EntryPoint = "ClipCursor")]
    private static extern bool ClipCursorNone(IntPtr rect);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint count, INPUT[] inputs, int size);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SendMessageW")]
    public static extern IntPtr SendMessageText(IntPtr hwnd, uint msg, IntPtr wParam, string lParam);

    [DllImport("user32.dll", EntryPoint = "SendMessageW")]
    public static extern IntPtr SendMessageInt(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    private static extern int GetSystemMetrics(int index);

    [DllImport("user32.dll")]
    private static extern bool SetProcessDPIAware();

    public static void MakeDpiAware()
    {
        try { SetProcessDPIAware(); } catch { }
    }

    public static uint PidOf(IntPtr hwnd)
    {
        uint pid;
        GetWindowThreadProcessId(hwnd, out pid);
        return pid;
    }

    public static string ClassOf(IntPtr hwnd)
    {
        StringBuilder buffer = new StringBuilder(256);
        GetClassNameW(hwnd, buffer, buffer.Capacity);
        return buffer.ToString();
    }

    public static string TitleOf(IntPtr hwnd)
    {
        int length = GetWindowTextLengthW(hwnd);
        if (length <= 0)
        {
            return string.Empty;
        }
        StringBuilder buffer = new StringBuilder(length + 1);
        GetWindowTextW(hwnd, buffer, buffer.Capacity);
        return buffer.ToString();
    }

    public static IntPtr[] TopLevelForPid(uint wanted)
    {
        List<IntPtr> list = new List<IntPtr>();
        EnumWindows(delegate(IntPtr hwnd, IntPtr lparam)
        {
            if (PidOf(hwnd) == wanted)
            {
                list.Add(hwnd);
            }
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }

    public static IntPtr[] ChildrenOf(IntPtr parent)
    {
        List<IntPtr> list = new List<IntPtr>();
        EnumChildWindows(parent, delegate(IntPtr hwnd, IntPtr lparam)
        {
            list.Add(hwnd);
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }

    public static IntPtr FindChildByTitle(IntPtr parent, string title)
    {
        IntPtr found = IntPtr.Zero;
        EnumChildWindows(parent, delegate(IntPtr hwnd, IntPtr lparam)
        {
            if (TitleOf(hwnd) == title)
            {
                found = hwnd;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr PointWindow(int x, int y)
    {
        POINT point;
        point.X = x;
        point.Y = y;
        return WindowFromPoint(point);
    }

    public static IntPtr RootOf(IntPtr hwnd)
    {
        if (hwnd == IntPtr.Zero)
        {
            return IntPtr.Zero;
        }
        return GetAncestor(hwnd, 2);
    }

    public static IntPtr ForegroundRoot()
    {
        IntPtr foreground = GetForegroundWindow();
        if (foreground == IntPtr.Zero)
        {
            return IntPtr.Zero;
        }
        return GetAncestor(foreground, 2);
    }

    public static long ExStyle(IntPtr hwnd)
    {
        return GetWindowLongPtr64(hwnd, -20).ToInt64();
    }

    public static VisibleRectInfo GetVisibleRect(IntPtr hwnd)
    {
        RECT window;
        if (!GetWindowRect(hwnd, out window))
        {
            return null;
        }
        long windowWidth = (long)window.Right - window.Left;
        long windowHeight = (long)window.Bottom - window.Top;
        if (windowWidth <= 0 || windowHeight <= 0)
        {
            return null;
        }
        RECT visible;
        int hr = DwmGetWindowAttribute(hwnd, 9, out visible, Marshal.SizeOf(typeof(RECT)));
        if (hr == 0)
        {
            long left = Math.Min(Math.Max((long)visible.Left - window.Left, 0), windowWidth);
            long top = Math.Min(Math.Max((long)visible.Top - window.Top, 0), windowHeight);
            long right = Math.Min(Math.Max((long)visible.Right - window.Left, left), windowWidth);
            long bottom = Math.Min(Math.Max((long)visible.Bottom - window.Top, top), windowHeight);
            long width = right - left;
            long height = bottom - top;
            if (width > 0 && height > 0)
            {
                VisibleRectInfo info = new VisibleRectInfo();
                info.Left = window.Left + (int)left;
                info.Top = window.Top + (int)top;
                info.Width = (int)width;
                info.Height = (int)height;
                return info;
            }
        }
        VisibleRectInfo fallback = new VisibleRectInfo();
        fallback.Left = window.Left;
        fallback.Top = window.Top;
        fallback.Width = (int)windowWidth;
        fallback.Height = (int)windowHeight;
        return fallback;
    }

    public static bool ActivateWindow(IntPtr hwnd)
    {
        if (!IsWindow(hwnd) || !IsWindowVisible(hwnd) || IsIconic(hwnd))
        {
            return false;
        }
        IntPtr foreground = GetForegroundWindow();
        uint ignored;
        uint foregroundThread = foreground == IntPtr.Zero ? 0 : GetWindowThreadProcessId(foreground, out ignored);
        uint currentThread = GetCurrentThreadId();
        bool attached = foregroundThread != 0 && foregroundThread != currentThread &&
            AttachThreadInput(currentThread, foregroundThread, true);
        try
        {
            ShowWindow(hwnd, 9);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        }
        finally
        {
            if (attached)
            {
                AttachThreadInput(currentThread, foregroundThread, false);
            }
        }
        Thread.Sleep(35);
        if (GetAncestor(GetForegroundWindow(), 2) == hwnd)
        {
            return true;
        }
        SetWindowPos(hwnd, new IntPtr(-1), 0, 0, 0, 0, 0x0002 | 0x0001 | 0x0040);
        SetForegroundWindow(hwnd);
        SetWindowPos(hwnd, new IntPtr(-2), 0, 0, 0, 0, 0x0002 | 0x0001 | 0x0040);
        Thread.Sleep(35);
        return GetAncestor(GetForegroundWindow(), 2) == hwnd;
    }

    public static int LastCursorX;
    public static int LastCursorY;

    public static int ClickAt(int x, int y, bool rightButton, IntPtr expectedRoot, uint expectedPid)
    {
        int screenWidth = GetSystemMetrics(0);
        int screenHeight = GetSystemMetrics(1);
        if (screenWidth <= 1 || screenHeight <= 1 || x < 0 || y < 0 || x >= screenWidth || y >= screenHeight)
        {
            return -3000;
        }
        if (expectedRoot == IntPtr.Zero || expectedPid == 0)
        {
            return -3001;
        }
        RECT clip = new RECT();
        clip.Left = x;
        clip.Top = y;
        clip.Right = x + 1;
        clip.Bottom = y + 1;
        if (!ClipCursorRect(ref clip))
        {
            return -3002;
        }
        try
        {
            if (!SetCursorPos(x, y))
            {
                return -1000 - Marshal.GetLastWin32Error();
            }
            Thread.Sleep(15);
            POINT actual = new POINT();
            if (!GetCursorPos(out actual) || actual.X != x || actual.Y != y)
            {
                LastCursorX = actual.X;
                LastCursorY = actual.Y;
                return -2000;
            }
            // Revalidacion inmediata con el cursor ya fijado en el punto.
            IntPtr foreground = GetForegroundWindow();
            if (foreground == IntPtr.Zero || GetAncestor(foreground, 2) != expectedRoot)
            {
                return -4001;
            }
            POINT checkPoint;
            checkPoint.X = x;
            checkPoint.Y = y;
            IntPtr hit = WindowFromPoint(checkPoint);
            uint hitPid;
            if (hit == IntPtr.Zero || GetAncestor(hit, 2) != expectedRoot ||
                GetWindowThreadProcessId(hit, out hitPid) == 0 || hitPid != expectedPid)
            {
                return -4002;
            }
            // Un unico SendInput con movimiento absoluto + down + up evita que
            // un desplazamiento externo del cursor cambie el punto del clic.
            int normalizedX = (int)Math.Round((double)x * 65535.0 / (double)(screenWidth - 1));
            int normalizedY = (int)Math.Round((double)y * 65535.0 / (double)(screenHeight - 1));
            INPUT[] inputs = new INPUT[3];
            inputs[0].type = 0;
            inputs[0].mi.dx = normalizedX;
            inputs[0].mi.dy = normalizedY;
            inputs[0].mi.dwFlags = 0x0001u | 0x8000u;
            inputs[1].type = 0;
            inputs[1].mi.dwFlags = rightButton ? 0x0008u : 0x0002u;
            inputs[2].type = 0;
            inputs[2].mi.dwFlags = rightButton ? 0x0010u : 0x0004u;
            uint sent = SendInput(3, inputs, Marshal.SizeOf(typeof(INPUT)));
            if (sent != 3)
            {
                return (int)Marshal.GetLastWin32Error();
            }
            Thread.Sleep(25);
            return 0;
        }
        finally
        {
            ClipCursorNone(IntPtr.Zero);
        }
    }
}
"@

Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public sealed class InteractionPngStats
{
    public int Width;
    public int Height;
    public int PixelCount;
    public int[] Counts;
}

public static class InteractionPngInspector
{
    public static InteractionPngStats Analyze(string path, int[] rgbColors)
    {
        InteractionPngStats stats = new InteractionPngStats();
        stats.Counts = new int[rgbColors.Length];
        using (Bitmap bitmap = new Bitmap(path))
        {
            stats.Width = bitmap.Width;
            stats.Height = bitmap.Height;
            stats.PixelCount = bitmap.Width * bitmap.Height;
            Rectangle rect = new Rectangle(0, 0, bitmap.Width, bitmap.Height);
            BitmapData data = bitmap.LockBits(rect, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                byte[] row = new byte[Math.Abs(data.Stride)];
                for (int y = 0; y < bitmap.Height; y++)
                {
                    Marshal.Copy(IntPtr.Add(data.Scan0, y * data.Stride), row, 0, row.Length);
                    for (int x = 0; x < bitmap.Width; x++)
                    {
                        int r = row[x * 4 + 2];
                        int g = row[x * 4 + 1];
                        int b = row[x * 4];
                        int rgb = (r << 16) | (g << 8) | b;
                        for (int i = 0; i < rgbColors.Length; i++)
                        {
                            if (rgb == rgbColors[i])
                            {
                                stats.Counts[i]++;
                            }
                        }
                    }
                }
            }
            finally
            {
                bitmap.UnlockBits(data);
            }
        }
        return stats;
    }
}
"@

[InteractionWinNative]::MakeDpiAware()

$script:Passed = 0
$script:Failed = 0
$script:Failures = New-Object System.Collections.ArrayList
$script:InputClock = [Diagnostics.Stopwatch]::StartNew()
$script:TargetExeName = 'TraceInteractionSynthetic.exe'
$script:PngColors = [int[]]@(0xFF00AA, 0x00AAFF, 0x00FF00, 0xFFFF00, 0x800000, 0x402080)

function Write-Section {
    param([string]$Title)
    Write-Host ''
    Write-Host "== $Title =="
}

function Add-Pass {
    param([string]$Name)
    $script:Passed++
    Write-Host "[PASS] $Name"
}

function Add-Fail {
    param([string]$Name, [string]$Detail = '')
    $script:Failed++
    $message = if ([string]::IsNullOrEmpty($Detail)) { $Name } else { "$Name :: $Detail" }
    [void]$script:Failures.Add($message)
    Write-Host "[FAIL] $message"
}

function Assert-That {
    param(
        [bool]$Condition,
        [string]$Name,
        [string]$Detail = ''
    )
    if ($Condition) {
        Add-Pass $Name
        return
    }
    Add-Fail $Name $Detail
}

function Require-That {
    param(
        [bool]$Condition,
        [string]$Name,
        [string]$Detail = ''
    )
    if ($Condition) {
        Add-Pass $Name
        return
    }
    $message = if ([string]::IsNullOrEmpty($Detail)) { $Name } else { "$Name :: $Detail" }
    Add-Fail $Name $Detail
    throw "ASSERT_REQUIRED::$message"
}

function Wait-Until {
    param(
        [scriptblock]$Condition,
        [int]$TimeoutMs = 15000,
        [string]$Description = 'condicion',
        [int]$IntervalMs = 120
    )
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $lastError = $null
    while ($watch.ElapsedMilliseconds -lt $TimeoutMs) {
        try {
            $result = & $Condition
            if ($result) {
                return $result
            }
        } catch {
            $lastError = $_.Exception.Message
        }
        Start-Sleep -Milliseconds $IntervalMs
    }
    $suffix = ''
    if ($lastError) {
        $suffix = " Ultimo error: $lastError"
    }
    throw "Tiempo de espera agotado para $Description.$suffix"
}

function New-UIACondition {
    param(
        [System.Windows.Automation.AutomationProperty]$Property,
        [object]$Value
    )
    return [System.Windows.Automation.PropertyCondition]::new($Property, $Value)
}

function Find-ByTypeAndName {
    param($Root, [string]$Name, $ControlType)
    $nameCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::NameProperty) $Name
    $typeCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty) $ControlType
    $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@($nameCondition, $typeCondition))
    return $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Find-ByName {
    param($Root, [string]$Name)
    $condition = New-UIACondition ([System.Windows.Automation.AutomationElement]::NameProperty) $Name
    return $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-InteractionCard {
    param($TraceRoot)
    return Find-ByTypeAndName $TraceRoot 'Sesión manual' ([System.Windows.Automation.ControlType]::Group)
}

function Get-CaptureCard {
    param($TraceRoot)
    return Find-ByTypeAndName $TraceRoot 'Captura puntual' ([System.Windows.Automation.ControlType]::Group)
}

function Get-CardElementsLike {
    param($Card, [string]$Needle)
    $all = $Card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $hits = @()
    for ($i = 0; $i -lt $all.Count; $i++) {
        $element = $all.Item($i)
        if ($element.Current.Name -like "*$Needle*") {
            $hits += $element
        }
    }
    return $hits
}

function Find-CardElementExact {
    param($Card, [string]$Text)
    $all = $Card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    for ($i = 0; $i -lt $all.Count; $i++) {
        $element = $all.Item($i)
        if ($element.Current.Name -eq $Text) {
            return $element
        }
    }
    return $null
}

function Wait-CardExact {
    param(
        $TraceRoot,
        [string]$CardTitle,
        [string]$Text,
        [int]$TimeoutMs = 8000,
        [string]$Label = ''
    )
    return Wait-Until {
        $card = if ($CardTitle -eq 'Sesión manual') { Get-InteractionCard $TraceRoot } else { Get-CaptureCard $TraceRoot }
        if (-not $card) { return $null }
        return Find-CardElementExact $card $Text
    } $TimeoutMs "$Label texto exacto [$Text] en $CardTitle"
}

function Wait-CardContains {
    param(
        $TraceRoot,
        [string]$CardTitle,
        [string]$Needle,
        [int]$TimeoutMs = 8000,
        [string]$Label = ''
    )
    return Wait-Until {
        $card = if ($CardTitle -eq 'Sesión manual') { Get-InteractionCard $TraceRoot } else { Get-CaptureCard $TraceRoot }
        if (-not $card) { return $null }
        $hits = @(Get-CardElementsLike $card $Needle)
        if ($hits.Count -gt 0) { return $hits[0] }
        return $null
    } $TimeoutMs "$Label texto [$Needle] en $CardTitle"
}

function Wait-CardButtonEnabled {
    param(
        $TraceRoot,
        [string]$CardTitle,
        [string]$ButtonName,
        [int]$TimeoutMs = 8000,
        [string]$Label = ''
    )
    return Wait-Until {
        $card = if ($CardTitle -eq 'Sesión manual') { Get-InteractionCard $TraceRoot } else { Get-CaptureCard $TraceRoot }
        if (-not $card) { return $null }
        $button = Find-ByTypeAndName $card $ButtonName ([System.Windows.Automation.ControlType]::Button)
        if ($button -and $button.Current.IsEnabled) { return $button }
        return $null
    } $TimeoutMs "$Label boton [$ButtonName] habilitado en $CardTitle"
}

function Invoke-ButtonPattern {
    param($Button)
    $pattern = $Button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
}

function Get-CardCountsLive {
    param($Card)
    if ($null -eq $Card) { return $null }
    $all = $Card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $names = New-Object System.Collections.ArrayList
    for ($i = 0; $i -lt $all.Count; $i++) {
        $value = $all.Item($i).Current.Name
        if (-not [string]::IsNullOrWhiteSpace($value)) {
            [void]$names.Add($value.Trim())
        }
    }
    $clicks = $null
    $screenshots = $null
    for ($i = 1; $i -lt $names.Count; $i++) {
        $token = $names[$i]
        $previous = $names[$i - 1]
        if ($previous -match '^\d+$') {
            if ($token -match '^clics?(\s|·|$)') {
                $clicks = [int]$previous
            } elseif ($token -match '^capturas?(\s|·|$)') {
                $screenshots = [int]$previous
            }
        }
    }
    if ($null -eq $clicks -or $null -eq $screenshots) { return $null }
    return [pscustomobject]@{ Clicks = $clicks; Screenshots = $screenshots }
}

function Get-CountText {
    param([int]$Clicks, [int]$Screenshots)
    $clickWord = if ($Clicks -eq 1) { 'clic' } else { 'clics' }
    $shotWord = if ($Screenshots -eq 1) { 'captura' } else { 'capturas' }
    return "$Clicks $clickWord · $Screenshots $shotWord"
}

function Wait-CardCounts {
    param(
        $TraceRoot,
        [int]$Clicks,
        [int]$Screenshots,
        [int]$TimeoutMs = 6000,
        [string]$Label = ''
    )
    $expectedText = Get-CountText $Clicks $Screenshots
    try {
        return Wait-Until {
            $card = Get-InteractionCard $TraceRoot
            if (-not $card) { return $null }
            $counts = Get-CardCountsLive $card
            if ($null -ne $counts -and $counts.Clicks -eq $Clicks -and $counts.Screenshots -eq $Screenshots) {
                return $counts
            }
            return $null
        } $TimeoutMs "$Label contadores [$expectedText] en Sesión manual"
    } catch {
        $card = Get-InteractionCard $TraceRoot
        if ($card) {
            $all = $card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
            $names = @()
            for ($i = 0; $i -lt $all.Count; $i++) {
                $n = $all.Item($i).Current.Name
                if (-not [string]::IsNullOrWhiteSpace($n)) { $names += $n }
            }
            Write-Host "[DIAG] Textos tarjeta Sesion manual: $($names -join ' | ')"
        }
        throw
    }
}

function Test-CardCountsEqual {
    param($TraceRoot, [int]$Clicks, [int]$Screenshots)
    $card = Get-InteractionCard $TraceRoot
    if (-not $card) { return $false }
    $counts = Get-CardCountsLive $card
    return ($null -ne $counts -and $counts.Clicks -eq $Clicks -and $counts.Screenshots -eq $Screenshots)
}

function Get-BundleDirs {
    param([string]$Destination)
    return @(Get-ChildItem -LiteralPath $Destination -Directory -Filter 'TRACE-*' -ErrorAction SilentlyContinue | Sort-Object Name)
}

function Get-RelativeFileHashes {
    param([string]$BundleDirectory)
    $map = @{}
    $root = [IO.Path]::GetFullPath($BundleDirectory).TrimEnd('\') + '\'
    foreach ($file in @(Get-ChildItem -LiteralPath $BundleDirectory -Recurse -File -Force)) {
        $relative = $file.FullName.Substring($root.Length).Replace('\', '/')
        $map[$relative] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    return $map
}

function Assert-HashesEqual {
    param([hashtable]$Before, [hashtable]$After, [string]$Prefix)
    $keys = @($Before.Keys | Sort-Object)
    Assert-That ($After.Count -eq $Before.Count) "$Prefix conserva el numero de archivos" "antes=$($Before.Count) despues=$($After.Count)"
    foreach ($key in $keys) {
        Assert-That ($After.ContainsKey($key) -and $After[$key] -eq $Before[$key]) "$Prefix sin cambios: $key"
    }
}

function Open-FolderDialogAndPick {
    param(
        $TraceRoot,
        [int]$TracePid,
        [string]$Destination,
        [string]$CardTitle,
        [string]$Label
    )
    $button = Wait-CardButtonEnabled $TraceRoot $CardTitle 'Elegir carpeta' 8000 $Label
    Invoke-ButtonPattern $button

    $dialog = Wait-Until {
        $ownWindows = @([InteractionWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [InteractionWinNative]::ClassOf($_) -eq '#32770' })
        if ($ownWindows.Count -gt 0) { return $ownWindows[0] }
        return $null
    } 15000 "$Label dialogo nativo de carpeta de TRACE"
    Start-Sleep -Milliseconds 800

    $dialogRoot = [System.Windows.Automation.AutomationElement]::FromHandle($dialog)
    $edit = Wait-Until {
        $idCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::AutomationIdProperty) '1152'
        $classCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ClassNameProperty) 'Edit'
        $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@($idCondition, $classCondition))
        return $dialogRoot.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
    } 10000 "$Label campo Carpeta del selector nativo"
    $useButton = Wait-Until {
        return Find-ByName $dialogRoot 'Usar esta carpeta'
    } 10000 "$Label boton Usar esta carpeta"
    $editHwnd = [IntPtr]$edit.Current.NativeWindowHandle
    $useHwnd = [IntPtr]$useButton.Current.NativeWindowHandle
    Require-That ($editHwnd -ne [IntPtr]::Zero) "$Label selector nativo: campo Carpeta con HWND"
    Require-That ($useHwnd -ne [IntPtr]::Zero) "$Label selector nativo: boton Usar esta carpeta con HWND"

    [InteractionWinNative]::SendMessageText($editHwnd, 0x000C, [IntPtr]::Zero, $Destination) | Out-Null
    Start-Sleep -Milliseconds 250
    [InteractionWinNative]::SendMessageInt($useHwnd, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null

    Wait-Until {
        $remaining = @([InteractionWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [InteractionWinNative]::ClassOf($_) -eq '#32770' })
        return ($remaining.Count -eq 0)
    } 10000 "$Label cierre del dialogo de carpeta" | Out-Null
    Start-Sleep -Milliseconds 400

    $shown = Wait-CardExact $TraceRoot $CardTitle $Destination 8000 $Label
    Assert-That ($null -ne $shown) "$Label destino visible en TRACE" $Destination
}

function Start-SyntheticWindow {
    param(
        [string]$Exe,
        [string]$Mode,
        [int]$X,
        [int]$Y,
        [int]$Width,
        [int]$Height,
        [string]$Tag = '-',
        [int]$LingerMs = 0
    )
    $arguments = @($Mode, "$X", "$Y", "$Width", "$Height", $Tag, "$LingerMs")
    $process = Start-Process -FilePath $Exe -ArgumentList $arguments -PassThru
    Wait-Until {
        $process.Refresh()
        if ($process.HasExited) { throw "La ventana sintetica $Mode termino antes de aparecer." }
        return ($process.MainWindowHandle -ne [IntPtr]::Zero)
    } 10000 "ventana sintetica $Mode" | Out-Null
    $hwnd = $process.MainWindowHandle
    return [pscustomobject]@{
        Process = $process
        Pid = [uint32]$process.Id
        Hwnd = $hwnd
        Title = [InteractionWinNative]::TitleOf($hwnd)
        Mode = $Mode
    }
}

function Start-TraceApp {
    param([string]$Exe)
    $process = Start-Process -FilePath $Exe -PassThru
    Wait-Until {
        $process.Refresh()
        if ($process.HasExited) { throw 'TRACE termino antes de mostrar la ventana principal.' }
        return ($process.MainWindowHandle -ne [IntPtr]::Zero)
    } 20000 'ventana principal de TRACE' | Out-Null
    $hwnd = $process.MainWindowHandle
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    return [pscustomobject]@{
        Process = $process
        Pid = [int]$process.Id
        Hwnd = $hwnd
        Root = $root
        Title = [InteractionWinNative]::TitleOf($hwnd)
    }
}

function Select-TraceWindowRow {
    param($TraceRoot, [string]$Title, [uint32]$ProcessId, [string]$Label)
    $rowName = "$Title $($script:TargetExeName) PID $ProcessId"
    $row = Wait-Until {
        return Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
    } 25000 "$Label fila de ventana sintetica en TRACE"
    Require-That ($null -ne $row) "$Label TRACE enumera la ventana sintetica" $rowName
    $row.GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    Start-Sleep -Milliseconds 250
    $fresh = Wait-Until {
        return Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
    } 4000 "$Label fila refrescada"
    $fresh.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $selected = Wait-Until {
        $current = Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
        if ($current -and $current.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq [System.Windows.Automation.ToggleState]::On) { return $current }
        return $null
    } 8000 "$Label seleccion de la ventana sintetica"
    Assert-That ($null -ne $selected) "$Label ventana sintetica objetivo seleccionada"
    return $selected
}

function Stop-OwnProcess {
    param($Obj)
    if ($null -eq $Obj) { return }
    try {
        $process = $Obj.Process
        if ($null -ne $process) {
            $process.Refresh()
            if (-not $process.HasExited) {
                try {
                    if ($process.CloseMainWindow()) {
                        if ($process.WaitForExit(3000)) { return }
                    }
                } catch {
                }
                $process.Refresh()
                if (-not $process.HasExited) {
                    $process.Kill()
                    [void]$process.WaitForExit(5000)
                }
            }
        }
    } catch {
    }
}

function Close-OverlaySynthetic {
    param($Overlay, [string]$Label)
    if ($null -eq $Overlay) { return }
    $Overlay.Process.Refresh()
    if (-not $Overlay.Process.HasExited) {
        [void]$Overlay.Process.CloseMainWindow()
        $closed = Wait-Until {
            $Overlay.Process.Refresh()
            return $Overlay.Process.HasExited
        } 6000 "$Label cierre de ventana superpuesta" | Out-Null
        Assert-That ($Overlay.Process.HasExited) "$Label ventana superpuesta cerrada"
    }
}

function Get-IndicatorWindows {
    param([int]$TracePid)
    return @([InteractionWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object {
        [InteractionWinNative]::ClassOf($_) -eq 'TraceSessionIndicatorClass'
    })
}

function Wait-IndicatorVisible {
    param([int]$TracePid, [string]$ExpectedTitle, [string]$Label)
    $indicator = Wait-Until {
        $wins = @(Get-IndicatorWindows $TracePid)
        if ($wins.Count -eq 1 -and [InteractionWinNative]::IsWindowVisible($wins[0]) -and [InteractionWinNative]::TitleOf($wins[0]) -eq $ExpectedTitle) {
            return $wins[0]
        }
        return $null
    } 6000 "$Label indicador nativo visible con titulo [$ExpectedTitle]"
    Require-That ($null -ne $indicator -and $indicator -ne [IntPtr]::Zero) "$Label indicador nativo visible" $ExpectedTitle

    $exStyle = [InteractionWinNative]::ExStyle($indicator)
    Assert-That (($exStyle -band 0x8) -ne 0) "$Label indicador WS_EX_TOPMOST"
    Assert-That (($exStyle -band 0x20) -ne 0) "$Label indicador click-through WS_EX_TRANSPARENT"
    Assert-That (($exStyle -band 0x80) -ne 0) "$Label indicador WS_EX_TOOLWINDOW"
    Assert-That (($exStyle -band 0x80000) -ne 0) "$Label indicador WS_EX_LAYERED"
    Assert-That (($exStyle -band 0x08000000) -ne 0) "$Label indicador WS_EX_NOACTIVATE"

    $rect = New-Object 'InteractionWinNative+RECT'
    $ok = [InteractionWinNative]::GetWindowRect($indicator, [ref]$rect)
    Require-That $ok "$Label rectangulo del indicador legible"
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    Assert-That ($width -eq 232 -and $height -eq 38) "$Label dimensiones del indicador 232x38" "obtenido=${width}x${height}"
    Assert-That ([InteractionWinNative]::TitleOf($indicator) -eq $ExpectedTitle) "$Label titulo del indicador [$ExpectedTitle]" ([InteractionWinNative]::TitleOf($indicator))
    return $indicator
}

function Assert-IndicatorHidden {
    param([int]$TracePid, [string]$Label)
    $hidden = Wait-Until {
        $visible = @(Get-IndicatorWindows $TracePid | Where-Object { [InteractionWinNative]::IsWindowVisible($_) })
        return ($visible.Count -eq 0)
    } 6000 "$Label indicador nativo oculto"
    Assert-That ($hidden -eq $true) "$Label indicador nativo oculto tras detener/cerrar"
}

function Get-VisibleRectOrFail {
    param([IntPtr]$Hwnd, [string]$Label)
    $rect = [InteractionWinNative]::GetVisibleRect($Hwnd)
    Require-That ($null -ne $rect -and $rect.Width -gt 0 -and $rect.Height -gt 0) "$Label rectangulo visible del objetivo" "$rect"
    return $rect
}

function Test-SameRect {
    param($A, $B)
    return ($A.Left -eq $B.Left -and $A.Top -eq $B.Top -and $A.Width -eq $B.Width -and $A.Height -eq $B.Height)
}

function Invoke-TargetClick {
    param(
        $Target,
        [string]$TargetTitle,
        $BaselineRect,
        [IntPtr]$ChildHwnd,
        [int]$X,
        [int]$Y,
        [ValidateSet('left', 'right')][string]$Button,
        [ValidateSet('target', 'child')][string]$ExpectedHit,
        [string]$Label
    )
    $hwnd = [IntPtr]$Target.Hwnd
    $targetProcessId = [uint32]$Target.Pid
    if (-not [InteractionWinNative]::IsWindow($hwnd) -or
        [InteractionWinNative]::PidOf($hwnd) -ne $targetProcessId -or
        -not [InteractionWinNative]::IsWindowVisible($hwnd) -or
        [InteractionWinNative]::IsIconic($hwnd)) {
        throw "Entrada abortada ($Label): el objetivo cambio, se cerro o dejo de estar visible."
    }
    $currentRect = [InteractionWinNative]::GetVisibleRect($hwnd)
    if ($null -eq $currentRect -or -not (Test-SameRect $currentRect $BaselineRect)) {
        throw "Entrada abortada ($Label): cambio el rectangulo visible del objetivo."
    }
    if ([InteractionWinNative]::ForegroundRoot() -ne $hwnd) {
        [void][InteractionWinNative]::ActivateWindow($hwnd)
        Start-Sleep -Milliseconds 50
    }
    if ([InteractionWinNative]::ForegroundRoot() -ne $hwnd) {
        throw "Entrada abortada ($Label): el objetivo no pudo pasar a primer plano; no se envio el clic."
    }
    $hit = [InteractionWinNative]::PointWindow($X, $Y)
    if ($hit -eq [IntPtr]::Zero -or [InteractionWinNative]::RootOf($hit) -ne $hwnd -or [InteractionWinNative]::PidOf($hit) -ne $targetProcessId) {
        throw "Entrada abortada ($Label): el punto no pertenece al objetivo o a un hijo suyo; no se envio el clic."
    }
    $isTargetHit = ($hit -eq $hwnd)
    if ($ExpectedHit -eq 'target' -and -not $isTargetHit) {
        throw "Entrada abortada ($Label): se esperaba impacto en objetivo y el punto cae en un hijo."
    }
    if ($ExpectedHit -eq 'child' -and ($isTargetHit -or $hit -ne $ChildHwnd)) {
        throw "Entrada abortada ($Label): se esperaba impacto en el hijo sintetico esperado."
    }
    $relX = $X - $BaselineRect.Left
    $relY = $Y - $BaselineRect.Top
    if ($relX -lt 0 -or $relY -lt 0 -or $relX -ge $BaselineRect.Width -or $relY -ge $BaselineRect.Height) {
        throw "Entrada abortada ($Label): coordenada relativa fuera del rectangulo visible."
    }
    $right = ($Button -eq 'right')
    $rc = [InteractionWinNative]::ClickAt($X, $Y, $right, $hwnd, $targetProcessId)
    if ($rc -ne 0) {
        throw "Fallo SendInput ($Label): codigo $rc objetivo=($X,$Y) cursor=($([InteractionWinNative]::LastCursorX),$([InteractionWinNative]::LastCursorY))"
    }
    $clockMs = $script:InputClock.ElapsedMilliseconds
    return [pscustomobject]@{
        Label = $Label
        Button = $Button
        ExpectedHit = $ExpectedHit
        ScreenX = $X
        ScreenY = $Y
        RelX = $relX
        RelY = $relY
        Width = $BaselineRect.Width
        Height = $BaselineRect.Height
        ClockMs = $clockMs
    }
}

function Invoke-OwnedSyntheticClick {
    param(
        $Synthetic,
        [int]$X,
        [int]$Y,
        [string]$Button,
        [string]$Label
    )
    $hwnd = [IntPtr]$Synthetic.Hwnd
    $syntheticProcessId = [uint32]$Synthetic.Pid
    $isWindow = [InteractionWinNative]::IsWindow($hwnd)
    $isVisible = [InteractionWinNative]::IsWindowVisible($hwnd)
    $hit = [InteractionWinNative]::PointWindow($X, $Y)
    $sameRoot = ([InteractionWinNative]::RootOf($hit) -eq $hwnd)
    $samePid = ([InteractionWinNative]::PidOf($hit) -eq $syntheticProcessId)
    if (-not ($isWindow -and $isVisible -and $sameRoot -and $samePid)) {
        throw "Entrada abortada ($Label): el punto no pertenece a la ventana sintetica propia esperada; no se envio el clic."
    }
    if ([InteractionWinNative]::ForegroundRoot() -ne $hwnd) {
        [void][InteractionWinNative]::ActivateWindow($hwnd)
        Start-Sleep -Milliseconds 50
    }
    if ([InteractionWinNative]::ForegroundRoot() -ne $hwnd) {
        throw "Entrada abortada ($Label): la ventana sintetica propia no pudo pasar a primer plano; no se envio el clic."
    }
    $rc = [InteractionWinNative]::ClickAt($X, $Y, ($Button -eq 'right'), $hwnd, $syntheticProcessId)
    if ($rc -ne 0) {
        throw "Fallo SendInput ($Label): codigo $rc objetivo=($X,$Y) cursor=($([InteractionWinNative]::LastCursorX),$([InteractionWinNative]::LastCursorY))"
    }
    $clockMs = $script:InputClock.ElapsedMilliseconds
    return [pscustomobject]@{ Label = $Label; ClockMs = $clockMs; X = $X; Y = $Y; Button = $Button }
}

function Test-HasJsonProperty {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $false }
    return (@($Object.PSObject.Properties.Name) -contains $Name)
}

function Format-OffsetMs {
    param([long]$Ms)
    $millis = $Ms % 1000
    $secondsTotal = [math]::Floor($Ms / 1000)
    $seconds = $secondsTotal % 60
    $minutes = [math]::Floor($secondsTotal / 60) % 60
    $hours = [math]::Floor($secondsTotal / 3600)
    return ('{0:00}:{1:00}:{2:00}.{3:000}' -f $hours, $minutes, $seconds, $millis)
}

function Assert-PngSignature {
    param([string]$Path, [string]$Label)
    $bytes = [IO.File]::ReadAllBytes($Path)
    $ok = $bytes.Length -ge 8 -and
        $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47 -and
        $bytes[4] -eq 0x0D -and $bytes[5] -eq 0x0A -and $bytes[6] -eq 0x1A -and $bytes[7] -eq 0x0A
    Assert-That $ok "$Label PNG con firma valida"
}

function Assert-InteractionBundleBase {
    param(
        [IO.DirectoryInfo]$Bundle,
        [string]$Label,
        [string]$TargetTitle
    )
    $jsonPath = Join-Path $Bundle.FullName 'session.json'
    $mdPath = Join-Path $Bundle.FullName 'session.md'
    $shotsDir = Join-Path $Bundle.FullName 'screenshots'

    Require-That (Test-Path -LiteralPath $jsonPath -PathType Leaf) "$Label existe session.json"
    Require-That (Test-Path -LiteralPath $mdPath -PathType Leaf) "$Label existe session.md"
    Require-That (Test-Path -LiteralPath $shotsDir -PathType Container) "$Label existe carpeta screenshots"
    $topLevel = @(Get-ChildItem -LiteralPath $Bundle.FullName -Force)
    Assert-That ($topLevel.Count -eq 3) "$Label estructura exacta del bundle v0.2" "entradas=$($topLevel.Count)"
    Assert-That ($Bundle.Name -match '^TRACE-\d{8}-\d{6}(-\d+)?$') "$Label nombre de carpeta TRACE valido" $Bundle.Name

    $raw = [IO.File]::ReadAllText($jsonPath, [Text.Encoding]::UTF8)
    Assert-That ($raw -match '^\{\r?\n  "contract_version": "0\.2"') "$Label JSON pretty con contract_version 0.2"
    Assert-That ($raw.EndsWith("`n")) "$Label JSON con salto de linea final"
    Assert-That ($raw -notmatch '"(?:screen_x|screen_y|absolute_x|absolute_y|screenX|screenY)"') "$Label JSON sin coordenadas absolutas de pantalla"
    $json = $raw | ConvertFrom-Json

    Assert-That ($json.contract_version -eq '0.2') "$Label JSON contract_version 0.2"
    Assert-That ($json.session_id -eq $Bundle.Name) "$Label JSON session_id coincide con la carpeta"
    Assert-That ($json.title -eq "Sesión manual · $TargetTitle") "$Label JSON titulo de sesion manual con objetivo ficticio" $json.title
    Assert-That ($json.captured_at -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$') "$Label JSON captured_at UTC RFC3339 con milisegundos"
    Assert-That ($json.application.name -eq $script:TargetExeName) "$Label JSON aplicacion objetivo"
    Assert-That ($json.application.executable -eq $script:TargetExeName) "$Label JSON ejecutable objetivo"
    Assert-That ($json.environment.os_version -eq $script:ExpectedOsVersion) "$Label JSON os_version coincide con fuente independiente" "$($json.environment.os_version) vs $($script:ExpectedOsVersion)"
    Assert-That ($json.environment.os_build -eq $script:ExpectedOsBuild) "$Label JSON os_build coincide con fuente independiente" "$($json.environment.os_build) vs $($script:ExpectedOsBuild)"
    Assert-That ($json.capture_policy.redact_secrets -eq $true) "$Label JSON capture_policy.redact_secrets true"

    $buttons = @($json.interaction_policy.buttons | ForEach-Object { [string]$_ }) -join ','
    Assert-That ($buttons -eq 'left,right') "$Label JSON interaction_policy.buttons solo left,right" $buttons
    Assert-That ($json.interaction_policy.target_scope -eq 'target_and_children') "$Label JSON interaction_policy.target_scope"
    Assert-That ($json.interaction_policy.relative_coordinates -eq $true) "$Label JSON interaction_policy.relative_coordinates true"
    Assert-That ($json.interaction_policy.collects_keyboard -eq $false) "$Label JSON interaction_policy sin teclado"
    Assert-That ($json.interaction_policy.collects_text -eq $false) "$Label JSON interaction_policy sin texto"
    Assert-That ($json.interaction_policy.collects_clipboard -eq $false) "$Label JSON interaction_policy sin portapapeles"
    Assert-That ($json.interaction_policy.collects_pointer_path -eq $false) "$Label JSON interaction_policy sin recorrido de puntero"

    $shots = @($json.screenshots)
    Require-That ($shots.Count -gt 0) "$Label JSON catalogo de capturas no vacio"
    $shotById = @{}
    $shotByPath = @{}
    $shotInfos = New-Object System.Collections.ArrayList
    foreach ($shot in $shots) {
        $id = [string]$shot.id
        Assert-That (-not $shotById.ContainsKey($id)) "$Label JSON id de captura unico [$id]"
        Assert-That ($shot.path -match '^screenshots/\d{2}-[a-z-]+\.png$') "$Label JSON ruta relativa PNG valida [$id]" $shot.path
        $shotById[$id] = $shot
        $shotByPath[[string]$shot.path] = $id
        $full = Join-Path $Bundle.FullName (([string]$shot.path) -replace '/', '\')
        Require-That (Test-Path -LiteralPath $full -PathType Leaf) "$Label existe PNG referenciado [$($shot.path)]"
        Assert-PngSignature $full "$Label [$id]"
        $hash = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLowerInvariant()
        Assert-That ($shot.sha256 -match '^[0-9a-f]{64}$') "$Label JSON sha256 hexadecimal [$id]"
        Assert-That ($shot.sha256 -eq $hash) "$Label JSON sha256 coincide con PNG [$id]" "$($shot.sha256) vs $hash"
        $stats = [InteractionPngInspector]::Analyze($full, $script:PngColors)
        Assert-That ($stats.Width -gt 0 -and $stats.Height -gt 0) "$Label PNG decodificable [$id]"
        Assert-That ($shot.width -eq $stats.Width -and $shot.height -eq $stats.Height) "$Label JSON dimensiones coinciden con PNG [$id]" "json=$($shot.width)x$($shot.height) png=$($stats.Width)x$($stats.Height)"
        $targetPixels = $stats.Counts[0] + $stats.Counts[1]
        Assert-That ($targetPixels -gt ($stats.PixelCount / 2)) "$Label PNG mayoria de patron objetivo sintetico [$id]" "objetivo=$targetPixels total=$($stats.PixelCount)"
        Assert-That ($stats.Counts[0] -gt 10000) "$Label PNG pixeles magenta objetivo [$id]" "conteo=$($stats.Counts[0])"
        Assert-That ($stats.Counts[1] -gt 10000) "$Label PNG pixeles cian objetivo [$id]" "conteo=$($stats.Counts[1])"
        Assert-That ($stats.Counts[2] -eq 0 -and $stats.Counts[3] -eq 0 -and $stats.Counts[4] -eq 0) "$Label PNG sin pixeles de ventana superpuesta [$id]" "lima=$($stats.Counts[2]) amarillo=$($stats.Counts[3]) rojo=$($stats.Counts[4])"
        Assert-That ($stats.Counts[5] -gt 1000) "$Label PNG incluye hijo sintetico morado [$id]" "conteo=$($stats.Counts[5])"
        [void]$shotInfos.Add([pscustomobject]@{
            Id = $id
            Path = [string]$shot.path
            Width = [int]$stats.Width
            Height = [int]$stats.Height
            Sha256 = $hash
            Caption = [string]$shot.caption
            Magenta = $stats.Counts[0]
            Cyan = $stats.Counts[1]
            ChildPurple = $stats.Counts[5]
        })
    }

    $diskShots = @(Get-ChildItem -LiteralPath $shotsDir -Recurse -File -Force)
    Assert-That ($diskShots.Count -eq $shots.Count) "$Label un PNG en disco por cada captura del catalogo" "disco=$($diskShots.Count) catalogo=$($shots.Count)"
    foreach ($file in $diskShots) {
        $rel = 'screenshots/' + $file.FullName.Substring(([IO.Path]::GetFullPath($shotsDir).TrimEnd('\') + '\').Length).Replace('\', '/')
        Assert-That ($shotByPath.ContainsKey($rel)) "$Label PNG en disco referenciado por el catalogo [$rel]"
    }

    $events = @($json.events)
    Require-That ($events.Count -gt 0) "$Label JSON linea temporal no vacia"
    $prevMs = [long]-1
    $shotEventTimes = @{}
    $markers = New-Object System.Collections.ArrayList
    $clickInfos = New-Object System.Collections.ArrayList
    $screenshotEvents = 0
    foreach ($ev in $events) {
        $atMs = [long]$ev.at_ms
        Assert-That ($atMs -ge 0) "$Label JSON at_ms no negativo"
        Assert-That ($atMs -ge $prevMs) "$Label JSON eventos ordenados por at_ms" "actual=$atMs previo=$prevMs"
        $prevMs = $atMs
        $type = [string]$ev.event.type
        if ($type -eq 'marker') {
            [void]$markers.Add([pscustomobject]@{
                AtMs = $atMs
                Kind = [string]$ev.event.kind
                Label = [string]$ev.event.label
            })
        } elseif ($type -eq 'screenshot') {
            $sid = [string]$ev.event.screenshot_id
            $screenshotEvents++
            Assert-That ($shotById.ContainsKey($sid)) "$Label JSON evento screenshot referencia captura existente [$sid]"
            Assert-That (-not $shotEventTimes.ContainsKey($sid)) "$Label JSON captura referenciada una sola vez en linea temporal [$sid]"
            $shotEventTimes[$sid] = $atMs
        } elseif ($type -eq 'click') {
            $click = $ev.event
            $hasBefore = (Test-HasJsonProperty $click 'before_screenshot_id') -and ($null -ne $click.before_screenshot_id)
            $after = $click.after_capture
            $hasAfterId = Test-HasJsonProperty $after 'screenshot_id'
            $hasAfterAt = Test-HasJsonProperty $after 'captured_at_ms'
            $status = [string]$after.status
            [void]$clickInfos.Add([pscustomobject]@{
                AtMs = $atMs
                Button = [string]$click.button
                X = [int]$click.x
                Y = [int]$click.y
                Width = [int]$click.target_width
                Height = [int]$click.target_height
                Hit = [string]$click.hit
                BeforeId = if ($hasBefore) { [string]$click.before_screenshot_id } else { $null }
                AfterStatus = $status
                AfterId = if ($hasAfterId) { [string]$after.screenshot_id } else { $null }
                AfterCapturedAt = if ($hasAfterAt) { [long]$after.captured_at_ms } else { [long]-1 }
                HasAfterId = $hasAfterId
                HasAfterAt = $hasAfterAt
            })
        } else {
            Assert-That $false "$Label JSON tipo de evento conocido" $type
        }
    }
    Assert-That ($shotEventTimes.Count -eq $shots.Count) "$Label cada captura del catalogo tiene evento screenshot" "eventos=$($shotEventTimes.Count) catalogo=$($shots.Count)"
    Assert-That ($screenshotEvents -eq $shots.Count) "$Label numero de eventos screenshot igual al catalogo"

    $startMarkers = @($markers | Where-Object { $_.Kind -eq 'start' })
    $endMarkers = @($markers | Where-Object { $_.Kind -eq 'end' })
    Assert-That ($startMarkers.Count -eq 1) "$Label un marcador start"
    Assert-That ($endMarkers.Count -eq 1) "$Label un marcador end"
    if ($startMarkers.Count -eq 1) {
        Assert-That ($startMarkers[0].AtMs -eq 0) "$Label marcador start en at_ms 0"
        Assert-That ($startMarkers[0].Label -eq 'Inicio de la sesión manual') "$Label etiqueta marcador start"
    }
    if ($endMarkers.Count -eq 1) {
        $last = $events[$events.Count - 1]
        Assert-That ($last.event.type -eq 'marker' -and $last.event.kind -eq 'end') "$Label marcador end cierra la linea temporal"
    }

    foreach ($ci in $clickInfos) {
        Assert-That ($ci.Button -eq 'left' -or $ci.Button -eq 'right') "$Label clic con boton permitido" $ci.Button
        Assert-That ($ci.Hit -eq 'target' -or $ci.Hit -eq 'child') "$Label clic con zona permitida" $ci.Hit
        Assert-That ($ci.X -ge 0 -and $ci.Y -ge 0 -and $ci.X -lt $ci.Width -and $ci.Y -lt $ci.Height) "$Label clic con coordenadas relativas dentro del objetivo" "x=$($ci.X) y=$($ci.Y) de $($ci.Width)x$($ci.Height)"
        if ($null -ne $ci.BeforeId) {
            Assert-That ($shotEventTimes.ContainsKey($ci.BeforeId)) "$Label captura previa existe en catalogo [$($ci.BeforeId)]"
            if ($shotEventTimes.ContainsKey($ci.BeforeId)) {
                Assert-That ($shotEventTimes[$ci.BeforeId] -le $ci.AtMs) "$Label captura previa no posterior al clic [$($ci.BeforeId)]"
            }
        }
        if ($ci.AfterStatus -eq 'linked') {
            Assert-That ($ci.HasAfterId -and $ci.HasAfterAt) "$Label captura linked declara screenshot_id y captured_at_ms"
            if ($ci.HasAfterId) {
                Assert-That ($shotEventTimes.ContainsKey($ci.AfterId)) "$Label captura posterior existe en catalogo [$($ci.AfterId)]"
                if ($shotEventTimes.ContainsKey($ci.AfterId)) {
                    Assert-That ($shotEventTimes[$ci.AfterId] -eq $ci.AfterCapturedAt) "$Label captura posterior coincide con su evento screenshot [$($ci.AfterId)]"
                }
                if ($shotById.ContainsKey($ci.AfterId)) {
                    $afterShot = $shotById[$ci.AfterId]
                    Assert-That ($afterShot.width -eq $ci.Width -and $afterShot.height -eq $ci.Height) "$Label captura posterior tiene dimensiones del clic [$($ci.AfterId)]"
                }
            }
            Assert-That ($ci.AfterCapturedAt -gt $ci.AtMs) "$Label captura posterior estrictamente posterior al clic"
            Assert-That (($ci.AfterCapturedAt - $ci.AtMs) -ge 300) "$Label captura posterior respeta espera de 300 ms" "delta=$($ci.AfterCapturedAt - $ci.AtMs)"
        } else {
            Assert-That (-not $ci.HasAfterId -and -not $ci.HasAfterAt) "$Label captura no vinculada [$($ci.AfterStatus)] sin screenshot_id ni captured_at_ms"
            Assert-That (@('ambiguous_overlap', 'paused', 'window_changed', 'capture_failed', 'stopped', 'target_closed', 'limit_reached') -contains $ci.AfterStatus) "$Label estado de captura posterior conocido [$($ci.AfterStatus)]"
        }
    }

    $markdown = [IO.File]::ReadAllText($mdPath, [Text.Encoding]::UTF8)
    Assert-That ($markdown.Contains($Bundle.Name)) "$Label Markdown incluye session_id"
    Assert-That ($markdown.Contains('- **Contrato:** `0.2`')) "$Label Markdown declara contrato 0.2"
    Assert-That ($markdown.Contains('## Referencias PNG')) "$Label Markdown seccion Referencias PNG"
    Assert-That ($markdown.Contains('## Línea temporal')) "$Label Markdown seccion Linea temporal"
    $escapedTarget = $TargetTitle.Replace('-', '\-')
    Assert-That ($markdown.Contains($escapedTarget)) "$Label Markdown incluye titulo sintetico escapado"
    foreach ($sinfo in $shotInfos) {
        Assert-That ($markdown.Contains($sinfo.Id)) "$Label Markdown referencia id de captura [$($sinfo.Id)]"
        Assert-That ($markdown.Contains($sinfo.Path)) "$Label Markdown incluye ruta relativa PNG [$($sinfo.Path)]"
        Assert-That ($markdown.Contains($sinfo.Sha256)) "$Label Markdown incluye SHA-256 del PNG [$($sinfo.Id)]"
        Assert-That ($markdown.Contains("$($sinfo.Width)×$($sinfo.Height) px")) "$Label Markdown incluye dimensiones PNG [$($sinfo.Id)]"
    }
    $links = @([regex]::Matches($markdown, '!\[[^\]]*\]\(([^)]+)\)'))
    Assert-That ($links.Count -eq $shotInfos.Count) "$Label Markdown un enlace de imagen por captura" "enlaces=$($links.Count) capturas=$($shotInfos.Count)"
    $linkedPaths = @{}
    foreach ($match in $links) {
        $linkPath = $match.Groups[1].Value
        Assert-That ($shotByPath.ContainsKey($linkPath)) "$Label enlace Markdown apunta a ruta del catalogo [$linkPath]"
        Assert-That (-not $linkedPaths.ContainsKey($linkPath)) "$Label enlace Markdown sin duplicados [$linkPath]"
        $linkedPaths[$linkPath] = $true
        $resolved = [IO.Path]::GetFullPath((Join-Path $Bundle.FullName ($linkPath -replace '/', '\')))
        Assert-That (Test-Path -LiteralPath $resolved -PathType Leaf) "$Label enlace Markdown resuelve a PNG existente [$linkPath]"
    }
    $clickHeadings = @([regex]::Matches($markdown, '(?m)^### `\d{2}:\d{2}:\d{2}\.\d{3}` · Clic (izquierdo|derecho)$'))
    Assert-That ($clickHeadings.Count -eq $clickInfos.Count) "$Label Markdown una seccion por clic" "secciones=$($clickHeadings.Count) clics=$($clickInfos.Count)"
    $markerHeadings = @([regex]::Matches($markdown, '· Marcador · '))
    Assert-That ($markerHeadings.Count -eq $markers.Count) "$Label Markdown una seccion por marcador" "secciones=$($markerHeadings.Count) marcadores=$($markers.Count)"
    foreach ($ci in $clickInfos) {
        $posLine = '- **Posición relativa:** `x=' + $ci.X + ', y=' + $ci.Y + '` de `' + $ci.Width + '×' + $ci.Height + '` px'
        Assert-That ($markdown.Contains($posLine)) "$Label Markdown posicion relativa de clic" $posLine
        $zone = if ($ci.Hit -eq 'target') { 'objetivo' } else { 'hijo del objetivo' }
        Assert-That ($markdown.Contains("- **Zona:** $zone")) "$Label Markdown zona de clic [$zone]"
        $beforeText = if ($null -ne $ci.BeforeId) { '`' + $ci.BeforeId + '`' } else { 'no disponible' }
        Assert-That ($markdown.Contains("- **Captura previa:** $beforeText")) "$Label Markdown captura previa de clic"
        if ($ci.AfterStatus -eq 'linked') {
            $afterText = '`' + $ci.AfterId + '` en `' + (Format-OffsetMs $ci.AfterCapturedAt) + '`'
            Assert-That ($markdown.Contains("- **Captura posterior:** $afterText")) "$Label Markdown captura posterior vinculada"
        } else {
            $afterText = 'no vinculada (`' + $ci.AfterStatus + '`)'
            Assert-That ($markdown.Contains("- **Captura posterior:** $afterText")) "$Label Markdown captura posterior no vinculada [$($ci.AfterStatus)]"
        }
    }

    $hashes = Get-RelativeFileHashes $Bundle.FullName
    return [pscustomobject]@{
        Bundle = $Bundle
        Json = $json
        RawJson = $raw
        Markdown = $markdown
        Events = $events
        Markers = @($markers)
        Clicks = @($clickInfos)
        Screenshots = @($shotInfos)
        ScreenshotById = $shotById
        ScreenshotEventTimes = $shotEventTimes
        Hashes = $hashes
        JsonPath = $jsonPath
        MarkdownPath = $mdPath
    }
}

function Assert-CaptureV01Bundle {
    param(
        [IO.DirectoryInfo]$Bundle,
        [string]$Label,
        [string]$TargetTitle
    )
    $jsonPath = Join-Path $Bundle.FullName 'session.json'
    $mdPath = Join-Path $Bundle.FullName 'session.md'
    $pngPath = Join-Path $Bundle.FullName 'screenshots\01-captura.png'

    Require-That (Test-Path -LiteralPath $jsonPath -PathType Leaf) "$Label existe session.json v0.1"
    Require-That (Test-Path -LiteralPath $mdPath -PathType Leaf) "$Label existe session.md v0.1"
    Require-That (Test-Path -LiteralPath $pngPath -PathType Leaf) "$Label existe screenshots/01-captura.png"
    $topLevel = @(Get-ChildItem -LiteralPath $Bundle.FullName -Force)
    Assert-That ($topLevel.Count -eq 3) "$Label estructura exacta del bundle v0.1" "entradas=$($topLevel.Count)"
    $shotFiles = @(Get-ChildItem -LiteralPath (Join-Path $Bundle.FullName 'screenshots') -File -Force)
    Assert-That ($shotFiles.Count -eq 1 -and $shotFiles[0].Name -eq '01-captura.png') "$Label un unico PNG en screenshots v0.1"
    Assert-That ($Bundle.Name -match '^TRACE-\d{8}-\d{6}(-\d+)?$') "$Label nombre de carpeta TRACE valido" $Bundle.Name

    Assert-PngSignature $pngPath $Label
    $pngHash = (Get-FileHash -LiteralPath $pngPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $stats = [InteractionPngInspector]::Analyze($pngPath, $script:PngColors)
    $targetPixels = $stats.Counts[0] + $stats.Counts[1]
    Assert-That ($stats.Width -gt 0 -and $stats.Height -gt 0) "$Label PNG v0.1 decodificable"
    Assert-That ($stats.Counts[0] -gt 10000) "$Label PNG v0.1 pixeles magenta objetivo" "conteo=$($stats.Counts[0])"
    Assert-That ($stats.Counts[1] -gt 10000) "$Label PNG v0.1 pixeles cian objetivo" "conteo=$($stats.Counts[1])"
    Assert-That ($targetPixels -gt ($stats.PixelCount / 2)) "$Label PNG v0.1 mayoria patron objetivo" "objetivo=$targetPixels total=$($stats.PixelCount)"
    Assert-That ($stats.Counts[2] -eq 0) "$Label PNG v0.1 excluye lima superpuesto" "conteo=$($stats.Counts[2])"
    Assert-That ($stats.Counts[3] -eq 0) "$Label PNG v0.1 excluye amarillo superpuesto" "conteo=$($stats.Counts[3])"
    Assert-That ($stats.Counts[4] -eq 0) "$Label PNG v0.1 excluye marca rojo oscuro superpuesta" "conteo=$($stats.Counts[4])"

    $raw = [IO.File]::ReadAllText($jsonPath, [Text.Encoding]::UTF8)
    $json = $raw | ConvertFrom-Json
    Assert-That ($json.contract_version -eq '0.1') "$Label JSON v0.1 contract_version 0.1"
    Assert-That (-not (Test-HasJsonProperty $json 'interaction_policy')) "$Label JSON v0.1 sin interaction_policy"
    Assert-That ($json.session_id -eq $Bundle.Name) "$Label JSON v0.1 session_id coincide con carpeta"
    Assert-That ($json.title -like "Captura puntual*$TargetTitle*") "$Label JSON v0.1 titulo incluye objetivo ficticio" $json.title
    Assert-That ($json.captured_at -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$') "$Label JSON v0.1 captured_at UTC RFC3339"
    Assert-That ($json.application.name -eq $script:TargetExeName) "$Label JSON v0.1 aplicacion objetivo"
    Assert-That ($json.application.executable -eq $script:TargetExeName) "$Label JSON v0.1 ejecutable objetivo"
    Assert-That ($json.environment.os_version -eq $script:ExpectedOsVersion) "$Label JSON v0.1 os_version independiente"
    Assert-That ($json.environment.os_build -eq $script:ExpectedOsBuild) "$Label JSON v0.1 os_build independiente"

    $shots = @($json.screenshots)
    Require-That ($shots.Count -eq 1) "$Label JSON v0.1 una captura en catalogo"
    $shot = $shots[0]
    Assert-That ($shot.id -eq 'captura-01') "$Label JSON v0.1 id captura-01"
    Assert-That ($shot.path -eq 'screenshots/01-captura.png') "$Label JSON v0.1 ruta relativa PNG"
    Assert-That ($shot.caption -eq 'Captura puntual de la ventana seleccionada') "$Label JSON v0.1 caption de captura"
    Assert-That ($shot.width -eq $stats.Width -and $shot.height -eq $stats.Height) "$Label JSON v0.1 dimensiones coinciden con PNG"
    Assert-That ($shot.sha256 -eq $pngHash) "$Label JSON v0.1 sha256 coincide con PNG"
    $events = @($json.events)
    Require-That ($events.Count -eq 1) "$Label JSON v0.1 un evento"
    Assert-That ($events[0].at_ms -eq 0) "$Label JSON v0.1 evento at_ms 0"
    Assert-That ($events[0].event.type -eq 'screenshot') "$Label JSON v0.1 evento screenshot"
    Assert-That ($events[0].event.screenshot_id -eq 'captura-01') "$Label JSON v0.1 evento referencia captura-01"

    $markdown = [IO.File]::ReadAllText($mdPath, [Text.Encoding]::UTF8)
    Assert-That ($markdown.Contains($Bundle.Name)) "$Label Markdown v0.1 session_id"
    Assert-That ($markdown.Contains('## Referencias PNG')) "$Label Markdown v0.1 Referencias PNG"
    Assert-That ($markdown.Contains('captura-01')) "$Label Markdown v0.1 referencia captura-01"
    Assert-That ($markdown.Contains('screenshots/01-captura.png')) "$Label Markdown v0.1 ruta relativa PNG"
    Assert-That ($markdown.Contains($pngHash)) "$Label Markdown v0.1 SHA-256 del PNG"
    Assert-That ($markdown.Contains('![Captura puntual de la ventana seleccionada](screenshots/01-captura.png)')) "$Label Markdown v0.1 enlace de imagen"
    $links = @([regex]::Matches($markdown, '!\[[^\]]*\]\(([^)]+)\)'))
    Assert-That ($links.Count -eq 1) "$Label Markdown v0.1 un enlace de imagen"
    $escapedTarget = $TargetTitle.Replace('-', '\-')
    Assert-That ($markdown.Contains($escapedTarget)) "$Label Markdown v0.1 titulo sintetico escapado"
    $hashes = Get-RelativeFileHashes $Bundle.FullName
    return [pscustomobject]@{
        Bundle = $Bundle
        Json = $json
        Markdown = $markdown
        Width = $stats.Width
        Height = $stats.Height
        Sha256 = $pngHash
        Hashes = $hashes
        Magenta = $stats.Counts[0]
        Cyan = $stats.Counts[1]
        OverlayLime = $stats.Counts[2]
        OverlayYellow = $stats.Counts[3]
        OverlayDarkRed = $stats.Counts[4]
    }
}

function Wait-NewBundle {
    param(
        [string]$Destination,
        [string[]]$BaselineNames,
        [string]$Label,
        [int]$TimeoutMs = 20000
    )
    return Wait-Until {
        $hits = @(Get-BundleDirs $Destination | Where-Object {
            $BaselineNames -notcontains $_.Name -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'session.json') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'session.md') -PathType Leaf)
        })
        if ($hits.Count -ge 1) { return $hits[0] }
        return $null
    } $TimeoutMs "$Label bundle nuevo en destino"
}

function Get-BaselineBundleNames {
    param([string]$Destination)
    return @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
}

function Assert-NoNewBundles {
    param([string]$Destination, [string[]]$BaselineNames, [string]$Label)
    $now = @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
    $newNames = @($now | Where-Object { $BaselineNames -notcontains $_ })
    Assert-That ($newNames.Count -eq 0) "$Label sin bundles nuevos antes de exportar" "nuevos=$($newNames -join ',')"
}

function Start-TargetBaseline {
    param($Target)
    $vis = Get-VisibleRectOrFail $Target.Hwnd 'Objetivo sintetico'
    $child = [InteractionWinNative]::FindChildByTitle($Target.Hwnd, 'HIJO-SINTETICO-006')
    Require-That ($child -ne [IntPtr]::Zero) 'Objetivo sintetico tiene hijo nativo HIJO-SINTETICO-006'
    Assert-That ([InteractionWinNative]::PidOf($child) -eq $Target.Pid) 'Hijo sintetico pertenece al proceso objetivo'
    Assert-That ([InteractionWinNative]::RootOf($child) -eq $Target.Hwnd) 'Hijo sintetico tiene raiz en el objetivo'
    $childRect = New-Object 'InteractionWinNative+RECT'
    Require-That ([InteractionWinNative]::GetWindowRect($child, [ref]$childRect)) 'Rectangulo del hijo sintetico legible'
    $childCenterX = [int](($childRect.Left + $childRect.Right) / 2)
    $childCenterY = [int](($childRect.Top + $childRect.Bottom) / 2)
    return [pscustomobject]@{
        Visible = $vis
        ChildHwnd = $child
        ChildCenterX = $childCenterX
        ChildCenterY = $childCenterY
        ChildRelX = $childCenterX - $vis.Left
        ChildRelY = $childCenterY - $vis.Top
    }
}

function Invoke-ScenarioMain {
    $label = 'Main'
    $scenarioDir = Join-Path $runDir $label
    $dest = Join-Path $scenarioDir 'destino'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null

    $target = $null
    $foreign = $null
    $overlay = $null
    $overlay2 = $null
    $trace = $null
    $title = 'TRACE-SINTETICO-OBJETIVO-006A Cliente Ficticio'

    try {
        Write-Section "Escenario Main · sesion manual completa y regresion v0.1"
        $workingArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
        $targetX = [Math]::Max($workingArea.Left, $workingArea.Left + 40)
        $targetY = [Math]::Max($workingArea.Top, $workingArea.Top + 80)
        $targetW = 560
        $targetH = 400
        $foreignX = [Math]::Max($targetX + $targetW + 24, $workingArea.Right - 324)
        $foreignY = $targetY
        if ($foreignX + 300 -gt $workingArea.Right) {
            $foreignX = [Math]::Max($workingArea.Left, $workingArea.Right - 324)
        }
        $target = Start-SyntheticWindow -Exe $syntheticExe -Mode 'target' -X $targetX -Y $targetY -Width $targetW -Height $targetH -Tag 'A' -LingerMs 0
        Assert-That ($target.Title -eq $title) 'Objetivo sintetico A con titulo esperado' $target.Title
        $foreign = Start-SyntheticWindow -Exe $syntheticExe -Mode 'other' -X $foreignX -Y $foreignY -Width 300 -Height 220 -Tag '-' -LingerMs 0
        Assert-That ($foreign.Title -eq 'TRACE-SINTETICO-AJENA-006 Ficticio') 'Otra ventana sintetica con titulo esperado' $foreign.Title
        Assert-That ($foreign.Pid -ne $target.Pid) 'Otra ventana sintetica es otro proceso propio'
        Write-Host "Objetivo A: PID $($target.Pid) HWND 0x$('{0:X}' -f $target.Hwnd.ToInt64())"
        Write-Host "Ajena: PID $($foreign.Pid) HWND 0x$('{0:X}' -f $foreign.Hwnd.ToInt64())"

        $trace = Start-TraceApp $tracePath
        $root = $trace.Root
        $card = Wait-Until { Get-InteractionCard $root } 40000 'Main tarjeta Sesion manual'
        $startButton = Wait-Until {
            $c = Get-InteractionCard $root
            if (-not $c) { return $null }
            return Find-ByTypeAndName $c 'Iniciar sesión manual' ([System.Windows.Automation.ControlType]::Button)
        } 10000 'Main boton Iniciar sesion manual presente'
        Assert-That ($startButton -and -not $startButton.Current.IsEnabled) 'Iniciar sesion deshabilitado sin destino'

        $selectedRow = Select-TraceWindowRow $root $title $target.Pid 'Main'
        $foreignRowName = "TRACE-SINTETICO-AJENA-006 Ficticio $($script:TargetExeName) PID $($foreign.Pid)"
        $foreignRow = Wait-Until { Find-ByTypeAndName $root $foreignRowName ([System.Windows.Automation.ControlType]::Button) } 8000 'Main fila ventana ajena sintetica'
        Assert-That ($null -ne $foreignRow) 'TRACE enumera tambien la otra ventana sintetica propia'

        Open-FolderDialogAndPick -TraceRoot $root -TracePid $trace.Pid -Destination $dest -CardTitle 'Sesión manual' -Label 'Main'
        $startButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Iniciar sesión manual' 6000 'Main'
        Assert-That ($null -ne $startButton) 'Iniciar sesion habilitado con objetivo y destino'

        Write-Host '-- Inicio de sesion manual e indicador --'
        Invoke-ButtonPattern $startButton
        Wait-CardExact $root 'Sesión manual' 'Grabando sesión manual' 8000 'Main'
        Wait-CardExact $root 'Sesión manual' 'Grabando' 4000 'Main'
        Wait-CardCounts $root 0 1 6000 'Main inicial' | Out-Null
        Assert-That ($null -ne (Find-ByName $root 'Sesión manual grabando')) 'Barra superior indica Sesion manual grabando'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Grabando' 'Main inicio')
        Assert-That ((@(Get-BundleDirs $dest)).Count -eq 0) 'Destino aun sin evidencia exportada al iniciar'

        $pauseCheckCard = Wait-Until { Get-InteractionCard $root } 4000 'Main tarjeta activa'
        $chooseInteraction = Find-ByTypeAndName $pauseCheckCard 'Cambiar carpeta' ([System.Windows.Automation.ControlType]::Button)
        Assert-That ($chooseInteraction -and -not $chooseInteraction.Current.IsEnabled) 'Destino de sesion bloqueado durante grabacion (selector Sesion manual)'
        $lockedHelp = Find-CardElementExact $pauseCheckCard 'El destino queda fijado durante la sesión manual.'
        Assert-That ($null -ne $lockedHelp) 'Ayuda visible de destino fijado durante sesion'
        $captureCard = Wait-Until { Get-CaptureCard $root } 4000 'Main tarjeta Captura puntual'
        $captureChoose = Find-ByTypeAndName $captureCard 'Cambiar carpeta' ([System.Windows.Automation.ControlType]::Button)
        $captureSubmit = Find-ByTypeAndName $captureCard 'Capturar y exportar' ([System.Windows.Automation.ControlType]::Button)
        Assert-That ($captureChoose -and -not $captureChoose.Current.IsEnabled) 'Selector de destino de captura puntual bloqueado durante sesion'
        Assert-That ($captureSubmit -and -not $captureSubmit.Current.IsEnabled) 'Captura puntual bloqueada durante sesion'
        $rowName = "$title $($script:TargetExeName) PID $($target.Pid)"
        $rowNow = Find-ByTypeAndName $root $rowName ([System.Windows.Automation.ControlType]::Button)
        Assert-That ($rowNow -and -not $rowNow.Current.IsEnabled) 'Fila de ventana objetivo bloqueada durante sesion'

        $baseline = Start-TargetBaseline $target
        $vis = $baseline.Visible
        $childHwnd = $baseline.ChildHwnd
        $p1x = $vis.Left + 35
        $p1y = $vis.Top + 110
        $p2x = $vis.Left + $vis.Width - 35
        $p2y = $vis.Top + 110
        $p3x = $baseline.ChildCenterX
        $p3y = $baseline.ChildCenterY
        $p5x = $vis.Left + 150
        $p5y = $vis.Top + 90
        $p7x = $vis.Left + 90
        $p7y = $vis.Top + 80
        $p8x = $vis.Left + 200
        $p8y = $vis.Top + 80
        Write-Host "Objetivo visible: $vis | hijo centro rel ($($baseline.ChildRelX),$($baseline.ChildRelY))"

        $specs = New-Object System.Collections.ArrayList
        Write-Host '-- Clics izquierdo/derecho en objetivo e hijo --'

        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p1x -Y $p1y -Button 'left' -ExpectedHit 'target' -Label 'clic 1 izquierdo objetivo'))
        Wait-CardCounts $root 1 2 6000 'Main' | Out-Null
        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p2x -Y $p2y -Button 'right' -ExpectedHit 'target' -Label 'clic 2 derecho objetivo'))
        Wait-CardCounts $root 2 3 6000 'Main' | Out-Null
        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p3x -Y $p3y -Button 'left' -ExpectedHit 'child' -Label 'clic 3 izquierdo hijo'))
        Wait-CardCounts $root 3 4 6000 'Main' | Out-Null
        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p3x -Y $p3y -Button 'right' -ExpectedHit 'child' -Label 'clic 4 derecho hijo'))
        Wait-CardCounts $root 4 5 6000 'Main' | Out-Null

        Write-Host '-- Exclusion de otra ventana sintetica --'
        $foreignRect = [InteractionWinNative]::GetVisibleRect($foreign.Hwnd)
        $foreignClickX = [int](($foreignRect.Left + $foreignRect.Width / 2))
        $foreignClickY = [int](($foreignRect.Top + $foreignRect.Height / 2))
        [void][InteractionWinNative]::ActivateWindow($foreign.Hwnd)
        Start-Sleep -Milliseconds 80
        Require-That ([InteractionWinNative]::ForegroundRoot() -eq $foreign.Hwnd) 'Ajena sintetica pasa a primer plano para prueba de exclusion'
        [void](Invoke-OwnedSyntheticClick -Synthetic $foreign -X $foreignClickX -Y $foreignClickY -Button 'left' -Label 'clic en ventana ajena sintetica')
        Start-Sleep -Milliseconds 850
        $cardAfterForeign = Wait-Until { Get-InteractionCard $root } 4000 'Main tarjeta tras ajena'
        Assert-That (Test-CardCountsEqual $root 4 5) 'Clic en otra ventana sintetica no se registra (4 clics, 5 capturas)'
        Assert-That ($null -ne (Wait-IndicatorVisible $trace.Pid 'TRACE - Grabando' 'Main tras ajena')) 'Sesion sigue grabando tras clic en ventana ajena'

        $outerRect = New-Object 'InteractionWinNative+RECT'
        Require-That ([InteractionWinNative]::GetWindowRect($target.Hwnd, [ref]$outerRect)) 'Rectangulo exterior del objetivo legible'
        $overlay = Start-SyntheticWindow -Exe $syntheticExe -Mode 'overlay' -X $outerRect.Left -Y $outerRect.Top -Width ($outerRect.Right - $outerRect.Left) -Height ($outerRect.Bottom - $outerRect.Top) -Tag '-' -LingerMs 0
        Assert-That ([InteractionWinNative]::IsWindowVisible($overlay.Hwnd)) 'Ventana superpuesta sintetica visible para exclusion de clic'
        Assert-That (([InteractionWinNative]::ExStyle($overlay.Hwnd) -band 0x8) -ne 0) 'Ventana superpuesta sintetica es topmost'
        Start-Sleep -Milliseconds 300
        $overlayPointX = [int]($vis.Left + $vis.Width / 2)
        $overlayPointY = [int]($vis.Top + $vis.Height / 2)
        Assert-That ([InteractionWinNative]::RootOf([InteractionWinNative]::PointWindow($overlayPointX, $overlayPointY)) -eq $overlay.Hwnd) 'Ventana superpuesta sintetica tapa el objetivo en el punto de prueba'
        [void](Invoke-OwnedSyntheticClick -Synthetic $overlay -X $overlayPointX -Y $overlayPointY -Button 'left' -Label 'clic en superpuesta sintetica sobre objetivo')
        Start-Sleep -Milliseconds 850
        $cardAfterOverlay = Wait-Until { Get-InteractionCard $root } 4000 'Main tarjeta tras superpuesta'
        Assert-That (Test-CardCountsEqual $root 4 5) 'Clic en superpuesta sintetica sobre objetivo no se registra (4 clics, 5 capturas)'
        Close-OverlaySynthetic $overlay 'Main exclusion'
        $overlay = $null

        Write-Host '-- Pausa con captura pendiente --'
        $pauseCard = Wait-Until { Get-InteractionCard $root } 2000 'Main tarjeta antes de pausar'
        $pauseButton = Find-ByTypeAndName $pauseCard 'Pausar' ([System.Windows.Automation.ControlType]::Button)
        Require-That ($pauseButton -and $pauseButton.Current.IsEnabled) 'Boton Pausar disponible antes del clic pendiente'
        $pausePattern = $pauseButton.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
        $spec5 = Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p5x -Y $p5y -Button 'left' -ExpectedHit 'target' -Label 'clic 5 izquierdo objetivo con pausa pendiente'
        [void]$specs.Add($spec5)
        Start-Sleep -Milliseconds 50
        $pauseRequestClock = $script:InputClock.ElapsedMilliseconds
        try {
            $pausePattern.Invoke()
        } catch {
            $fallbackPause = Wait-CardButtonEnabled $root 'Sesión manual' 'Pausar' 1000 'Main pausa pendiente'
            Invoke-ButtonPattern $fallbackPause
        }
        Wait-CardExact $root 'Sesión manual' 'En pausa' 6000 'Main'
        Wait-CardExact $root 'Sesión manual' 'En pausa · no se recopilan clics' 4000 'Main'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Sesion en pausa' 'Main pausa')
        Assert-That ($null -ne (Find-ByName $root 'Sesión manual en pausa')) 'Barra superior indica Sesion manual en pausa'
        Wait-CardCounts $root 5 5 6000 'Main tras pausa pendiente' | Out-Null
        Write-Host "Latencia clic->pausa (reloj de prueba): $($pauseRequestClock - $spec5.ClockMs) ms"

        Write-Host '-- Clic ignorado durante pausa --'
        [void](Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X ($vis.Left + 60) -Y ($vis.Top + 90) -Button 'right' -ExpectedHit 'target' -Label 'clic en pausa que debe ignorarse')
        Start-Sleep -Milliseconds 850
        $cardPaused = Wait-Until { Get-InteractionCard $root } 4000 'Main tarjeta en pausa'
        Assert-That (Test-CardCountsEqual $root 5 5) 'Clic durante pausa no se registra (5 clics, 5 capturas)'
        Assert-That ($null -ne (Wait-IndicatorVisible $trace.Pid 'TRACE - Sesion en pausa' 'Main tras clic pausado')) 'Indicador sigue en pausa tras clic ignorado'

        Write-Host '-- Reanudacion --'
        $resumeButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Reanudar' 5000 'Main'
        $resumeRequestClock = $script:InputClock.ElapsedMilliseconds
        Invoke-ButtonPattern $resumeButton
        Wait-CardExact $root 'Sesión manual' 'Grabando sesión manual' 6000 'Main'
        Wait-CardExact $root 'Sesión manual' 'Grabando' 4000 'Main'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Grabando' 'Main reanudacion')
        Assert-That ($null -ne (Find-ByName $root 'Sesión manual grabando')) 'Barra superior indica grabacion tras reanudar'

        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p3x -Y $p3y -Button 'right' -ExpectedHit 'child' -Label 'clic 6 derecho hijo tras reanudar'))
        Wait-CardCounts $root 6 6 6000 'Main' | Out-Null

        Write-Host '-- Clics solapados --'
        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p7x -Y $p7y -Button 'left' -ExpectedHit 'target' -Label 'clic 7 izquierdo solapado'))
        Start-Sleep -Milliseconds 80
        [void]$specs.Add((Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $childHwnd -X $p8x -Y $p8y -Button 'right' -ExpectedHit 'target' -Label 'clic 8 derecho solapado'))
        Start-Sleep -Milliseconds 850
        Wait-CardCounts $root 8 7 7000 'Main' | Out-Null
        Write-Host "Separacion local clics solapados: $($specs[7].ClockMs - $specs[6].ClockMs) ms"

        Write-Host '-- Detener y exportar --'
        $baselineNames = Get-BaselineBundleNames $dest
        Assert-NoNewBundles $dest $baselineNames 'Main antes de detener'
        $stopButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Detener' 5000 'Main'
        Invoke-ButtonPattern $stopButton
        Wait-CardExact $root 'Sesión manual' 'Detenida' 8000 'Main'
        Wait-CardExact $root 'Sesión manual' 'Sesión detenida' 4000 'Main'
        Wait-CardExact $root 'Sesión manual' 'Sesión detenida por el usuario. Revísala y expórtala cuando quieras.' 4000 'Main'
        [void](Assert-IndicatorHidden $trace.Pid 'Main tras detener')
        Assert-NoNewBundles $dest $baselineNames 'Main tras detener sin exportar'
        $exportButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Exportar evidencia' 5000 'Main'
        Invoke-ButtonPattern $exportButton
        $bundle = Wait-NewBundle -Destination $dest -BaselineNames $baselineNames -Label 'Main' -TimeoutMs 30000
        Wait-CardExact $root 'Sesión manual' 'Exportada' 8000 'Main'
        Wait-CardExact $root 'Sesión manual' 'Evidencia exportada' 4000 'Main'
        $shownPath = Wait-CardExact $root 'Sesión manual' $bundle.FullName 4000 'Main'
        Assert-That ($null -ne $shownPath) 'Interfaz muestra ruta del bundle v0.2 exportado' $bundle.FullName
        $exportedText = Wait-CardContains $root 'Sesión manual' 'Sesión:' 4000 'Main'
        Assert-That ($null -ne $exportedText) 'Interfaz muestra resumen de sesion exportada con session_id' $bundle.Name
        $successCounts = Wait-CardCounts $root 8 7 4000 'Main exportada'
        Assert-That ($null -ne $successCounts) 'Interfaz muestra resumen 8 clics y 7 capturas'
        Assert-NoNewBundles $dest @($baselineNames + $bundle.Name) 'Main tras exportar una sola vez'
        Assert-That ((@(Get-BundleDirs $dest)).Count -eq 1) 'Destino Main contiene exactamente un bundle v0.2'

        $info = Assert-InteractionBundleBase -Bundle $bundle -Label 'Main v0.2' -TargetTitle $title
        $clicks = @($info.Clicks)
        $markers = @($info.Markers)
        Assert-That ($clicks.Count -eq 8) 'Main v0.2 registra exactamente 8 clics aceptados' "clics=$($clicks.Count)"
        Assert-That (@($info.Screenshots).Count -eq 7) 'Main v0.2 catalogo de 7 capturas' "capturas=$(@($info.Screenshots).Count)"
        Assert-That (@($markers | Where-Object { $_.Kind -eq 'checkpoint' }).Count -eq 2) 'Main v0.2 dos marcadores checkpoint (pausa y reanudacion)'
        Assert-That (@($info.Json.events).Count -eq 19) 'Main v0.2 linea temporal con 19 eventos' "eventos=$(@($info.Json.events).Count)"

        $expectedStatuses = @('linked', 'linked', 'linked', 'linked', 'paused', 'linked', 'ambiguous_overlap', 'linked')
        $expectedBefore = @('captura-01', 'captura-02', 'captura-03', 'captura-04', 'captura-05', 'captura-05', 'captura-06', 'captura-06')
        $expectedAfterIds = @('captura-02', 'captura-03', 'captura-04', 'captura-05', $null, 'captura-06', $null, 'captura-07')
        $expectedShotIds = @('captura-01', 'captura-02', 'captura-03', 'captura-04', 'captura-05', 'captura-06', 'captura-07')
        $expectedPaths = @('screenshots/01-inicial.png', 'screenshots/02-tras-clic.png', 'screenshots/03-tras-clic.png', 'screenshots/04-tras-clic.png', 'screenshots/05-tras-clic.png', 'screenshots/06-tras-clic.png', 'screenshots/07-tras-clic.png')
        $actualShotIds = @($info.Screenshots | ForEach-Object { $_.Id })
        $actualPaths = @($info.Screenshots | ForEach-Object { $_.Path })
        Assert-That (($actualShotIds -join ',') -eq ($expectedShotIds -join ',')) 'Main v0.2 ids de capturas esperados en orden' ($actualShotIds -join ',')
        Assert-That (($actualPaths -join ',') -eq ($expectedPaths -join ',')) 'Main v0.2 rutas relativas de capturas esperadas' ($actualPaths -join ',')

        if ($clicks.Count -eq $specs.Count) {
            for ($i = 0; $i -lt $clicks.Count; $i++) {
                $c = $clicks[$i]
                $s = $specs[$i]
                Assert-That ($c.Button -eq $s.Button) "Main v0.2 clic $($i + 1) boton [$($s.Button)]" $c.Button
                Assert-That ($c.Hit -eq $s.ExpectedHit) "Main v0.2 clic $($i + 1) zona [$($s.ExpectedHit)]" $c.Hit
                Assert-That ($c.X -eq $s.RelX -and $c.Y -eq $s.RelY) "Main v0.2 clic $($i + 1) coordenadas relativas exactas" "json=($($c.X),$($c.Y)) esperado=($($s.RelX),$($s.RelY))"
                Assert-That ($c.Width -eq $s.Width -and $c.Height -eq $s.Height) "Main v0.2 clic $($i + 1) dimensiones visibles del objetivo" "json=$($c.Width)x$($c.Height) esperado=$($s.Width)x$($s.Height)"
                Assert-That ($c.AfterStatus -eq $expectedStatuses[$i]) "Main v0.2 clic $($i + 1) estado posterior [$($expectedStatuses[$i])]" $c.AfterStatus
                Assert-That ($c.BeforeId -eq $expectedBefore[$i]) "Main v0.2 clic $($i + 1) captura previa [$($expectedBefore[$i])]" $c.BeforeId
                if ($null -ne $expectedAfterIds[$i]) {
                    Assert-That ($c.AfterId -eq $expectedAfterIds[$i]) "Main v0.2 clic $($i + 1) captura posterior vinculada [$($expectedAfterIds[$i])]" $c.AfterId
                } else {
                    Assert-That (-not $c.HasAfterId -and -not $c.HasAfterAt) "Main v0.2 clic $($i + 1) no vinculado sin captura posterior"
                }
                $jsonDelta = $c.AtMs - $clicks[0].AtMs
                $localDelta = $s.ClockMs - $specs[0].ClockMs
                Assert-That ([Math]::Abs($jsonDelta - $localDelta) -le 250) "Main v0.2 clic $($i + 1) tiempo relativo coherente con reloj de prueba" "json_delta=${jsonDelta}ms local_delta=${localDelta}ms"
            }
        } else {
            Add-Fail 'Main v0.2 comparacion de clics' "json=$($clicks.Count) esperados=$($specs.Count)"
        }

        if ($clicks.Count -eq 8) {
            $pauseMarker = @($markers | Where-Object { $_.Kind -eq 'checkpoint' -and $_.Label -eq 'Pausa de observación' }) | Select-Object -First 1
            $resumeMarker = @($markers | Where-Object { $_.Kind -eq 'checkpoint' -and $_.Label -eq 'Reanudación de observación' }) | Select-Object -First 1
            Assert-That ($null -ne $pauseMarker) 'Main v0.2 marcador Pausa de observación presente'
            Assert-That ($null -ne $resumeMarker) 'Main v0.2 marcador Reanudación de observación presente'
            if ($null -ne $pauseMarker -and $null -ne $resumeMarker) {
                $markerGap = $resumeMarker.AtMs - $pauseMarker.AtMs
                $localPauseGap = $resumeRequestClock - $pauseRequestClock
                Assert-That ($pauseMarker.AtMs -ge $clicks[4].AtMs) 'Main v0.2 pausa posterior al clic 5'
                Assert-That (($pauseMarker.AtMs - $clicks[4].AtMs) -lt 300) 'Main v0.2 pausa ocurre antes del plazo de captura de 300 ms' "delta=$($pauseMarker.AtMs - $clicks[4].AtMs)ms"
                Assert-That ($markerGap -ge 800) 'Main v0.2 reloj monotono avanza durante pausa' "gap=$markerGap ms"
                Assert-That ([Math]::Abs($markerGap - $localPauseGap) -le 350) 'Main v0.2 duracion de pausa coherente con reloj de prueba' "json=$markerGap ms local=$localPauseGap ms"
                Assert-That ($clicks[5].AtMs -ge $resumeMarker.AtMs) 'Main v0.2 clic 6 ocurre tras reanudar'
                $overlapGapJson = $clicks[7].AtMs - $clicks[6].AtMs
                $overlapGapLocal = $specs[7].ClockMs - $specs[6].ClockMs
                Assert-That ($overlapGapJson -lt 300) 'Main v0.2 clics solapados con separacion menor de 300 ms' "gap=$overlapGapJson ms"
                Assert-That ([Math]::Abs($overlapGapJson - $overlapGapLocal) -le 150) 'Main v0.2 separacion de clics solapados coherente con reloj de prueba' "json=$overlapGapJson ms local=$overlapGapLocal ms"
            }
            $linkedDeltas = @()
            foreach ($c in $clicks) {
                if ($c.AfterStatus -eq 'linked') {
                    $linkedDeltas += ($c.AfterCapturedAt - $c.AtMs)
                    Assert-That (($c.AfterCapturedAt - $c.AtMs) -lt 2000) 'Main v0.2 captura posterior completada con retardo razonable' "delta=$($c.AfterCapturedAt - $c.AtMs)ms"
                }
            }
            Write-Host "Retardos de captura posterior (ms): $($linkedDeltas -join ', ')"
            Write-Host "Pausa: clic5->marcador=$($pauseMarker.AtMs - $clicks[4].AtMs) ms; checkpoint pausa->reanudacion=$($resumeMarker.AtMs - $pauseMarker.AtMs) ms"
            Write-Host "Solapados: clic7->clic8 JSON=$($clicks[7].AtMs - $clicks[6].AtMs) ms; local=$($specs[7].ClockMs - $specs[6].ClockMs) ms"
        }

        $v02Hashes = $info.Hashes
        Write-Host "Bundle v0.2: $($bundle.FullName) | $($info.Screenshots[0].Width)x$($info.Screenshots[0].Height) | clics=$($clicks.Count) capturas=$(@($info.Screenshots).Count)"

        Write-Host '-- Regresion puntual v0.1 con superposicion --'
        $newSessionButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Nueva sesión' 5000 'Main'
        Invoke-ButtonPattern $newSessionButton
        Wait-CardExact $root 'Sesión manual' 'Disponible' 6000 'Main'
        $overlay2 = Start-SyntheticWindow -Exe $syntheticExe -Mode 'overlay' -X $outerRect.Left -Y $outerRect.Top -Width ($outerRect.Right - $outerRect.Left) -Height ($outerRect.Bottom - $outerRect.Top) -Tag '-' -LingerMs 0
        Start-Sleep -Milliseconds 350
        $points = @(
            @([int]($outerRect.Left + ($outerRect.Right - $outerRect.Left) / 2), [int]($outerRect.Top + ($outerRect.Bottom - $outerRect.Top) / 2)),
            @([int]($outerRect.Left + ($outerRect.Right - $outerRect.Left) / 4), [int]($outerRect.Top + ($outerRect.Bottom - $outerRect.Top) / 4)),
            @([int]($outerRect.Left + 3 * ($outerRect.Right - $outerRect.Left) / 4), [int]($outerRect.Top + 3 * ($outerRect.Bottom - $outerRect.Top) / 4))
        )
        $covered = $true
        foreach ($point in $points) {
            if ([InteractionWinNative]::RootOf([InteractionWinNative]::PointWindow($point[0], $point[1])) -ne $overlay2.Hwnd) { $covered = $false }
        }
        Assert-That $covered 'Regresion v0.1: superpuesta sintetica cubre exactamente el objetivo en 3 puntos'
        $baselineNamesV01 = Get-BaselineBundleNames $dest
        $captureButton = Wait-CardButtonEnabled $root 'Captura puntual' 'Capturar y exportar' 6000 'Main regresion v0.1'
        Invoke-ButtonPattern $captureButton
        $bundleV01 = Wait-NewBundle -Destination $dest -BaselineNames $baselineNamesV01 -Label 'Main regresion v0.1' -TimeoutMs 20000
        Wait-CardExact $root 'Captura puntual' 'Evidencia guardada' 8000 'Main regresion v0.1'
        $shownCapturePath = Wait-CardExact $root 'Captura puntual' $bundleV01.FullName 6000 'Main regresion v0.1'
        Assert-That ($null -ne $shownCapturePath) 'Interfaz muestra ruta del bundle v0.1' $bundleV01.FullName
        Assert-That ((@(Get-BundleDirs $dest)).Count -eq 2) 'Destino Main contiene bundle v0.2 y bundle v0.1'
        $infoV01 = Assert-CaptureV01Bundle -Bundle $bundleV01 -Label 'Regresion v0.1' -TargetTitle $title
        Assert-HashesEqual -Before $v02Hashes -After (Get-RelativeFileHashes $bundle.FullName) -Prefix 'Bundle v0.2 tras exportar v0.1'
        Close-OverlaySynthetic $overlay2 'Main regresion v0.1'
        $overlay2 = $null
        Write-Host "Bundle v0.1: $($bundleV01.FullName) | $($infoV01.Width)x$($infoV01.Height) | sha256=$($infoV01.Sha256)"
    } finally {
        Stop-OwnProcess $overlay2
        Stop-OwnProcess $overlay
        Stop-OwnProcess $foreign
        Stop-OwnProcess $target
        Stop-OwnProcess $trace
    }
}

function Invoke-ScenarioCloseActive {
    $scenarioDir = Join-Path $runDir 'CloseActive'
    $dest = Join-Path $scenarioDir 'destino-close-active'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $target = $null
    $trace = $null
    $title = 'TRACE-SINTETICO-OBJETIVO-006B Cliente Ficticio'
    try {
        Write-Section 'Escenario CloseActive · cierre de objetivo durante observacion activa'
        $workingArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
        $targetX = [Math]::Max($workingArea.Left, $workingArea.Left + 40)
        $targetY = [Math]::Max($workingArea.Top, $workingArea.Top + 80)
        $target = Start-SyntheticWindow -Exe $syntheticExe -Mode 'target' -X $targetX -Y $targetY -Width 560 -Height 400 -Tag 'B' -LingerMs 15000
        Assert-That ($target.Title -eq $title) 'CloseActive objetivo sintetico B con titulo esperado' $target.Title
        $trace = Start-TraceApp $tracePath
        $root = $trace.Root
        [void](Wait-Until { Get-InteractionCard $root } 40000 'CloseActive tarjeta Sesion manual')
        [void](Select-TraceWindowRow $root $title $target.Pid 'CloseActive')
        Open-FolderDialogAndPick -TraceRoot $root -TracePid $trace.Pid -Destination $dest -CardTitle 'Sesión manual' -Label 'CloseActive'
        $startButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Iniciar sesión manual' 6000 'CloseActive'
        Invoke-ButtonPattern $startButton
        Wait-CardExact $root 'Sesión manual' 'Grabando sesión manual' 8000 'CloseActive'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Grabando' 'CloseActive inicio')
        Wait-CardCounts $root 0 1 6000 'CloseActive inicial' | Out-Null

        $baseline = Start-TargetBaseline $target
        $vis = $baseline.Visible
        $spec = Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $baseline.ChildHwnd -X ($vis.Left + 55) -Y ($vis.Top + 110) -Button 'left' -ExpectedHit 'target' -Label 'CloseActive clic previo al cierre'
        Wait-CardCounts $root 1 2 6000 'CloseActive tras clic' | Out-Null
        $baselineNames = Get-BaselineBundleNames $dest
        Assert-NoNewBundles $dest $baselineNames 'CloseActive antes de cerrar objetivo'

        $target.Process.Refresh()
        Require-That (-not $target.Process.HasExited) 'CloseActive proceso objetivo vivo antes de cerrar'
        [void]$target.Process.CloseMainWindow()
        Wait-Until { return (-not [InteractionWinNative]::IsWindow($target.Hwnd)) } 6000 'CloseActive ventana objetivo cerrada' | Out-Null
        Assert-That (-not [InteractionWinNative]::IsWindow($target.Hwnd)) 'CloseActive HWND objetivo ya no existe'
        Wait-CardExact $root 'Sesión manual' 'Detenida' 12000 'CloseActive'
        Wait-CardContains $root 'Sesión manual' 'Observación detenida: la ventana objetivo se cerró.' 5000 'CloseActive' | Out-Null
        Assert-That ($null -ne (Find-CardElementExact (Wait-Until { Get-InteractionCard $root } 4000 'CloseActive tarjeta detenida') 'Observación detenida: la ventana objetivo se cerró.')) 'CloseActive motivo visible target_closed'
        [void](Assert-IndicatorHidden $trace.Pid 'CloseActive tras cierre')
        $target.Process.Refresh()
        Assert-That (-not $target.Process.HasExited) 'CloseActive proceso objetivo sigue vivo (cierre de ventana, no de aplicacion)'
        Assert-NoNewBundles $dest $baselineNames 'CloseActive parada automatica sin exportar'
        Wait-CardCounts $root 1 2 4000 'CloseActive detenida' | Out-Null

        $exportButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Exportar evidencia' 5000 'CloseActive'
        Invoke-ButtonPattern $exportButton
        $bundle = Wait-NewBundle -Destination $dest -BaselineNames $baselineNames -Label 'CloseActive' -TimeoutMs 30000
        Wait-CardExact $root 'Sesión manual' 'Exportada' 8000 'CloseActive'
        Wait-CardExact $root 'Sesión manual' 'Evidencia exportada' 4000 'CloseActive'
        Assert-That ($null -ne (Wait-CardExact $root 'Sesión manual' $bundle.FullName 4000 'CloseActive')) 'CloseActive interfaz muestra ruta exportada' $bundle.FullName

        $info = Assert-InteractionBundleBase -Bundle $bundle -Label 'CloseActive v0.2' -TargetTitle $title
        $clicks = @($info.Clicks)
        $markers = @($info.Markers)
        Assert-That ($clicks.Count -eq 1) 'CloseActive v0.2 un clic registrado' "clics=$($clicks.Count)"
        Assert-That (@($info.Screenshots).Count -eq 2) 'CloseActive v0.2 dos capturas (inicial y posterior)' "capturas=$(@($info.Screenshots).Count)"
        if ($clicks.Count -eq 1) {
            Assert-That ($clicks[0].Button -eq 'left' -and $clicks[0].Hit -eq 'target') 'CloseActive v0.2 clic izquierdo en objetivo'
            Assert-That ($clicks[0].X -eq $spec.RelX -and $clicks[0].Y -eq $spec.RelY) 'CloseActive v0.2 coordenadas relativas exactas' "json=($($clicks[0].X),$($clicks[0].Y)) esperado=($($spec.RelX),$($spec.RelY))"
            Assert-That ($clicks[0].AfterStatus -eq 'linked' -and $clicks[0].AfterId -eq 'captura-02') 'CloseActive v0.2 captura posterior vinculada antes del cierre' "$($clicks[0].AfterStatus) $($clicks[0].AfterId)"
        }
        $endMarkers = @($markers | Where-Object { $_.Kind -eq 'end' })
        Assert-That ($endMarkers.Count -eq 1 -and $endMarkers[0].Label -eq 'Fin de la sesión manual: objetivo cerrado') 'CloseActive v0.2 marcador end de objetivo cerrado' $(if ($endMarkers.Count -eq 1) { $endMarkers[0].Label } else { 'sin end' })
        Assert-That (@($markers | Where-Object { $_.Kind -eq 'checkpoint' }).Count -eq 0) 'CloseActive v0.2 sin checkpoints de pausa'
        Write-Host "Bundle CloseActive v0.2: $($bundle.FullName) | clics=$($clicks.Count) capturas=$(@($info.Screenshots).Count)"
    } finally {
        Stop-OwnProcess $target
        Stop-OwnProcess $trace
    }
}

function Invoke-ScenarioClosePaused {
    $scenarioDir = Join-Path $runDir 'ClosePaused'
    $dest = Join-Path $scenarioDir 'destino-close-paused'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $target = $null
    $trace = $null
    $title = 'TRACE-SINTETICO-OBJETIVO-006C Cliente Ficticio'
    try {
        Write-Section 'Escenario ClosePaused · cierre de objetivo durante pausa'
        $workingArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
        $targetX = [Math]::Max($workingArea.Left, $workingArea.Left + 40)
        $targetY = [Math]::Max($workingArea.Top, $workingArea.Top + 80)
        $target = Start-SyntheticWindow -Exe $syntheticExe -Mode 'target' -X $targetX -Y $targetY -Width 560 -Height 400 -Tag 'C' -LingerMs 15000
        Assert-That ($target.Title -eq $title) 'ClosePaused objetivo sintetico C con titulo esperado' $target.Title
        $trace = Start-TraceApp $tracePath
        $root = $trace.Root
        [void](Wait-Until { Get-InteractionCard $root } 40000 'ClosePaused tarjeta Sesion manual')
        [void](Select-TraceWindowRow $root $title $target.Pid 'ClosePaused')
        Open-FolderDialogAndPick -TraceRoot $root -TracePid $trace.Pid -Destination $dest -CardTitle 'Sesión manual' -Label 'ClosePaused'
        $startButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Iniciar sesión manual' 6000 'ClosePaused'
        Invoke-ButtonPattern $startButton
        Wait-CardExact $root 'Sesión manual' 'Grabando sesión manual' 8000 'ClosePaused'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Grabando' 'ClosePaused inicio')
        Wait-CardCounts $root 0 1 6000 'ClosePaused inicial' | Out-Null

        $baseline = Start-TargetBaseline $target
        $vis = $baseline.Visible
        $spec = Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $baseline.ChildHwnd -X ($vis.Left + 55) -Y ($vis.Top + 110) -Button 'left' -ExpectedHit 'target' -Label 'ClosePaused clic previo a la pausa'
        Wait-CardCounts $root 1 2 6000 'ClosePaused tras clic' | Out-Null

        $pauseButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Pausar' 5000 'ClosePaused'
        Invoke-ButtonPattern $pauseButton
        Wait-CardExact $root 'Sesión manual' 'En pausa' 6000 'ClosePaused'
        Wait-CardExact $root 'Sesión manual' 'En pausa · no se recopilan clics' 4000 'ClosePaused'
        [void](Wait-IndicatorVisible $trace.Pid 'TRACE - Sesion en pausa' 'ClosePaused pausa')

        [void](Invoke-TargetClick -Target $target -TargetTitle $title -BaselineRect $vis -ChildHwnd $baseline.ChildHwnd -X ($vis.Left + 80) -Y ($vis.Top + 90) -Button 'right' -ExpectedHit 'target' -Label 'ClosePaused clic en pausa que debe ignorarse')
        Start-Sleep -Milliseconds 750
        $cardPaused = Wait-Until { Get-InteractionCard $root } 4000 'ClosePaused tarjeta en pausa'
        Assert-That (Test-CardCountsEqual $root 1 2) 'ClosePaused clic en pausa no se registra antes de cerrar (1 clic, 2 capturas)'

        $baselineNames = Get-BaselineBundleNames $dest
        $target.Process.Refresh()
        Require-That (-not $target.Process.HasExited) 'ClosePaused proceso objetivo vivo antes de cerrar'
        [void]$target.Process.CloseMainWindow()
        Wait-Until { return (-not [InteractionWinNative]::IsWindow($target.Hwnd)) } 6000 'ClosePaused ventana objetivo cerrada' | Out-Null
        Assert-That (-not [InteractionWinNative]::IsWindow($target.Hwnd)) 'ClosePaused HWND objetivo ya no existe'
        Wait-CardExact $root 'Sesión manual' 'Detenida' 12000 'ClosePaused'
        $reasonElement = Wait-CardContains $root 'Sesión manual' 'Observación detenida: la ventana objetivo se cerró.' 5000 'ClosePaused'
        Assert-That ($null -ne $reasonElement) 'ClosePaused motivo visible target_closed'
        [void](Assert-IndicatorHidden $trace.Pid 'ClosePaused tras cierre')
        $target.Process.Refresh()
        Assert-That (-not $target.Process.HasExited) 'ClosePaused proceso objetivo sigue vivo (cierre de ventana en pausa)'
        Assert-NoNewBundles $dest $baselineNames 'ClosePaused parada automatica sin exportar'

        $exportButton = Wait-CardButtonEnabled $root 'Sesión manual' 'Exportar evidencia' 5000 'ClosePaused'
        Invoke-ButtonPattern $exportButton
        $bundle = Wait-NewBundle -Destination $dest -BaselineNames $baselineNames -Label 'ClosePaused' -TimeoutMs 30000
        Wait-CardExact $root 'Sesión manual' 'Exportada' 8000 'ClosePaused'
        Wait-CardExact $root 'Sesión manual' 'Evidencia exportada' 4000 'ClosePaused'
        Assert-That ($null -ne (Wait-CardExact $root 'Sesión manual' $bundle.FullName 4000 'ClosePaused')) 'ClosePaused interfaz muestra ruta exportada' $bundle.FullName

        $info = Assert-InteractionBundleBase -Bundle $bundle -Label 'ClosePaused v0.2' -TargetTitle $title
        $clicks = @($info.Clicks)
        $markers = @($info.Markers)
        Assert-That ($clicks.Count -eq 1) 'ClosePaused v0.2 un clic registrado (clic en pausa excluido)' "clics=$($clicks.Count)"
        Assert-That (@($info.Screenshots).Count -eq 2) 'ClosePaused v0.2 dos capturas (inicial y posterior)' "capturas=$(@($info.Screenshots).Count)"
        if ($clicks.Count -eq 1) {
            Assert-That ($clicks[0].Button -eq 'left' -and $clicks[0].Hit -eq 'target') 'ClosePaused v0.2 clic izquierdo en objetivo'
            Assert-That ($clicks[0].X -eq $spec.RelX -and $clicks[0].Y -eq $spec.RelY) 'ClosePaused v0.2 coordenadas relativas exactas' "json=($($clicks[0].X),$($clicks[0].Y)) esperado=($($spec.RelX),$($spec.RelY))"
            Assert-That ($clicks[0].AfterStatus -eq 'linked' -and $clicks[0].AfterId -eq 'captura-02') 'ClosePaused v0.2 captura posterior vinculada antes de pausar'
        }
        $checkpoints = @($markers | Where-Object { $_.Kind -eq 'checkpoint' })
        Assert-That ($checkpoints.Count -eq 1 -and $checkpoints[0].Label -eq 'Pausa de observación') 'ClosePaused v0.2 solo checkpoint de pausa'
        Assert-That (@($markers | Where-Object { $_.Kind -eq 'checkpoint' -and $_.Label -like 'Reanudación*' }).Count -eq 0) 'ClosePaused v0.2 sin marcador de reanudacion'
        $endMarkers = @($markers | Where-Object { $_.Kind -eq 'end' })
        Assert-That ($endMarkers.Count -eq 1 -and $endMarkers[0].Label -eq 'Fin de la sesión manual: objetivo cerrado') 'ClosePaused v0.2 marcador end de objetivo cerrado' $(if ($endMarkers.Count -eq 1) { $endMarkers[0].Label } else { 'sin end' })
        if ($checkpoints.Count -eq 1 -and $endMarkers.Count -eq 1) {
            Assert-That ($endMarkers[0].AtMs -ge $checkpoints[0].AtMs) 'ClosePaused v0.2 cierre posterior al checkpoint de pausa'
        }
        Write-Host "Bundle ClosePaused v0.2: $($bundle.FullName) | clics=$($clicks.Count) capturas=$(@($info.Screenshots).Count)"
    } finally {
        Stop-OwnProcess $target
        Stop-OwnProcess $trace
    }
}

function Invoke-ScenarioCaptureRegression {
    $scenarioDir = Join-Path $runDir 'CaptureRegression'
    $dest = Join-Path $scenarioDir 'destino-captura-v01'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $target = $null
    $overlay = $null
    $trace = $null
    $title = 'TRACE-SINTETICO-OBJETIVO-006R Cliente Ficticio'
    try {
        Write-Section 'Escenario CaptureRegression · captura puntual v0.1 con superposicion'
        $workingArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
        $targetX = [Math]::Max($workingArea.Left, $workingArea.Left + 40)
        $targetY = [Math]::Max($workingArea.Top, $workingArea.Top + 80)
        $target = Start-SyntheticWindow -Exe $syntheticExe -Mode 'target' -X $targetX -Y $targetY -Width 560 -Height 400 -Tag 'R' -LingerMs 0
        Assert-That ($target.Title -eq $title) 'CaptureRegression objetivo sintetico R con titulo esperado' $target.Title
        $trace = Start-TraceApp $tracePath
        $root = $trace.Root
        [void](Wait-Until { Get-InteractionCard $root } 40000 'CaptureRegression tarjeta Sesion manual')
        [void](Select-TraceWindowRow $root $title $target.Pid 'CaptureRegression')
        Open-FolderDialogAndPick -TraceRoot $root -TracePid $trace.Pid -Destination $dest -CardTitle 'Captura puntual' -Label 'CaptureRegression'
        $captureButton = Wait-CardButtonEnabled $root 'Captura puntual' 'Capturar y exportar' 6000 'CaptureRegression'
        Assert-That ($null -ne $captureButton) 'CaptureRegression boton Capturar y exportar habilitado'

        $outerRect = New-Object 'InteractionWinNative+RECT'
        Require-That ([InteractionWinNative]::GetWindowRect($target.Hwnd, [ref]$outerRect)) 'CaptureRegression rectangulo exterior del objetivo legible'
        $overlay = Start-SyntheticWindow -Exe $syntheticExe -Mode 'overlay' -X $outerRect.Left -Y $outerRect.Top -Width ($outerRect.Right - $outerRect.Left) -Height ($outerRect.Bottom - $outerRect.Top) -Tag '-' -LingerMs 0
        [void][InteractionWinNative]::SetWindowPos($overlay.Hwnd, [IntPtr](-1), $outerRect.Left, $outerRect.Top, $outerRect.Right - $outerRect.Left, $outerRect.Bottom - $outerRect.Top, 0x0040)
        Start-Sleep -Milliseconds 400
        Assert-That ($overlay.Pid -ne $target.Pid) 'CaptureRegression ventana superpuesta es proceso propio distinto'
        Assert-That ([InteractionWinNative]::IsWindowVisible($overlay.Hwnd) -and -not [InteractionWinNative]::IsIconic($overlay.Hwnd)) 'CaptureRegression ventana superpuesta visible y no minimizada'
        Assert-That (([InteractionWinNative]::ExStyle($overlay.Hwnd) -band 0x8) -ne 0) 'CaptureRegression ventana superpuesta WS_EX_TOPMOST'
        $overlayRect = New-Object 'InteractionWinNative+RECT'
        Require-That ([InteractionWinNative]::GetWindowRect($overlay.Hwnd, [ref]$overlayRect)) 'CaptureRegression rectangulo superpuesta legible'
        Assert-That ($overlayRect.Left -eq $outerRect.Left -and $overlayRect.Top -eq $outerRect.Top -and $overlayRect.Right -eq $outerRect.Right -and $overlayRect.Bottom -eq $outerRect.Bottom) 'CaptureRegression superpuesta cubre rectangulo exterior del objetivo'
        $width = $outerRect.Right - $outerRect.Left
        $height = $outerRect.Bottom - $outerRect.Top
        $points = @(
            @([int]($outerRect.Left + $width / 2), [int]($outerRect.Top + $height / 2)),
            @([int]($outerRect.Left + $width / 4), [int]($outerRect.Top + $height / 4)),
            @([int]($outerRect.Left + 3 * $width / 4), [int]($outerRect.Top + 3 * $height / 4))
        )
        $covered = $true
        foreach ($point in $points) {
            if ([InteractionWinNative]::RootOf([InteractionWinNative]::PointWindow($point[0], $point[1])) -ne $overlay.Hwnd) { $covered = $false }
        }
        Assert-That $covered 'CaptureRegression superpuesta sintetica encima del objetivo en 3 puntos'

        $captureButton = Wait-CardButtonEnabled $root 'Captura puntual' 'Capturar y exportar' 6000 'CaptureRegression'
        Invoke-ButtonPattern $captureButton
        $bundle = Wait-NewBundle -Destination $dest -BaselineNames @() -Label 'CaptureRegression' -TimeoutMs 20000
        Wait-CardExact $root 'Captura puntual' 'Evidencia guardada' 8000 'CaptureRegression'
        $shownPath = Wait-CardExact $root 'Captura puntual' $bundle.FullName 6000 'CaptureRegression'
        Assert-That ($null -ne $shownPath) 'CaptureRegression interfaz muestra ruta del bundle' $bundle.FullName
        Assert-That ((@(Get-BundleDirs $dest)).Count -eq 1) 'CaptureRegression crea exactamente un bundle v0.1'
        $info = Assert-CaptureV01Bundle -Bundle $bundle -Label 'CaptureRegression v0.1' -TargetTitle $title
        Close-OverlaySynthetic $overlay 'CaptureRegression'
        $overlay = $null
        Write-Host "Bundle v0.1 regresion: $($bundle.FullName) | $($info.Width)x$($info.Height) | sha256=$($info.Sha256)"
        Write-Host "Pixeles v0.1: magenta=$($info.Magenta) cian=$($info.Cyan) superpuesto=$($info.OverlayLime)/$($info.OverlayYellow)/$($info.OverlayDarkRed)"
    } finally {
        Stop-OwnProcess $overlay
        Stop-OwnProcess $target
        Stop-OwnProcess $trace
    }
}

function Invoke-ScenarioSafely {
    param([string]$Name, [scriptblock]$Body)
    try {
        & $Body
    } catch {
        $message = $_.Exception.Message
        if ($message -like 'ASSERT_REQUIRED::*') {
            Write-Host "[ABORT] $Name detenido por requisito no cumplido: $($message.Substring('ASSERT_REQUIRED::'.Length))"
        } else {
            Add-Fail "$Name abortado" $message
            Write-Host "[ABORT] $Name : $message"
        }
        if ($_.ScriptStackTrace) {
            Write-Host $_.ScriptStackTrace
        }
    }
}

$runId = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + ([Guid]::NewGuid().ToString('N').Substring(0, 6))
$baseWork = if ([string]::IsNullOrWhiteSpace($WorkRoot)) { Join-Path $env:TEMP 'TRACE-006A-interaction-tests' } else { $WorkRoot }
$runDir = Join-Path $baseWork $runId
New-Item -ItemType Directory -Force -Path $runDir | Out-Null

$syntheticExe = Join-Path $runDir 'TraceInteractionSynthetic.exe'
& $csc /nologo /target:winexe /optimize+ /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$syntheticExe" $syntheticSource
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $syntheticExe -PathType Leaf)) {
    throw 'No se pudo compilar la ventana sintetica de prueba.'
}

$traceHash = (Get-FileHash -LiteralPath $tracePath -Algorithm SHA256).Hash.ToLowerInvariant()
$independentOs = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
$independentVersion = [version]$independentOs.Version
$script:ExpectedOsVersion = "Windows $($independentVersion.Major).$($independentVersion.Minor)"
$script:ExpectedOsBuild = [string]$independentOs.BuildNumber
if ([string]::IsNullOrWhiteSpace($script:ExpectedOsVersion) -or [string]::IsNullOrWhiteSpace($script:ExpectedOsBuild)) {
    throw 'No se pudo obtener la version real de Windows desde Win32_OperatingSystem.'
}

Write-Host 'TRACE-006A - pruebas funcionales de sesion manual (Windows, UIA, ventanas sinteticas propias)'
Write-Host "Escenario solicitado: $Scenario"
Write-Host "Entorno: $([Environment]::OSVersion.VersionString) | PowerShell $($PSVersionTable.PSVersion) | Apartment $([Threading.Thread]::CurrentThread.GetApartmentState())"
Write-Host "Fuente independiente Win32_OperatingSystem: Caption [$($independentOs.Caption)] | Version [$($independentOs.Version)] | BuildNumber [$($independentOs.BuildNumber)]"
Write-Host "Version esperada en evidencia: os_version [$($script:ExpectedOsVersion)] | os_build [$($script:ExpectedOsBuild)]"
Write-Host "Ejecutable empaquetado: $tracePath"
Write-Host "SHA-256 ejecutable: $traceHash"
Write-Host "Ventana sintetica: $syntheticExe"
Write-Host "Directorio de artefactos temporales: $runDir"

$scenariosToRun = if ($Scenario -eq 'All') { @('Main', 'CaptureRegression', 'CloseActive', 'ClosePaused') } else { @($Scenario) }
foreach ($name in $scenariosToRun) {
    switch ($name) {
        'Main' { Invoke-ScenarioSafely $name { Invoke-ScenarioMain } }
        'CloseActive' { Invoke-ScenarioSafely $name { Invoke-ScenarioCloseActive } }
        'ClosePaused' { Invoke-ScenarioSafely $name { Invoke-ScenarioClosePaused } }
        'CaptureRegression' { Invoke-ScenarioSafely $name { Invoke-ScenarioCaptureRegression } }
    }
}

Write-Host ''
Write-Host '== Resumen =='
Write-Host "Artefactos conservados en: $runDir"
if ($script:Failures.Count -gt 0) {
    Write-Host 'Fallos registrados:'
    foreach ($failure in $script:Failures) {
        Write-Host " - $failure"
    }
}
Write-Host "[RESULT] $script:Passed comprobaciones superadas, $script:Failed fallidas"
if ($script:Failed -gt 0) { exit 1 }
exit 0
