<#
.SYNOPSIS
Pruebas funcionales reproducibles de TRACE-007 (UI Automation opt-in en la
sesion manual) sobre el ejecutable empaquetado, con ventanas sinteticas
propias y datos ficticios.

.DESCRIPTION
El script esta BLOQUEADO por defecto. Solo ejecuta acciones de escritorio
(ventanas sinteticas, SendInput, UIA sobre TRACE) si se pasa explicitamente
-AuthorizeDesktop. Sin ese interruptor termina con codigo 2 antes de cargar
ensamblados de automatizacion, compilar o lanzar procesos.

Cobertura (-Scenario):
  All               Ejecuta OptIn, NoUia, Isolation, Degraded, DegradedStop
                    y DegradedGeometry.
  OptIn             Opt-in por casilla (apagada por defecto), boton, editable,
                    contrasena, linea de eventos v0.3 y exportacion.
  NoUia             Sin opt-in conserva contrato v0.2 y no incluye datos UIA.
  Isolation         Ventana ajena y superpuesta propias no se registran; solo
                    controles del objetivo/PID aparecen en v0.3.
  Degraded          Observacion degradada por bloqueo del hilo del objetivo,
                    aviso visible y recuperacion en un clic posterior.
  DegradedStop      Detencion inmediata con consulta UIA pendiente -> stopped.
  DegradedGeometry  El objetivo se desplaza tras el clic -> target_changed.

Requisitos: Windows PowerShell 5.1 en STA, .NET Framework 4.x (csc.exe), el
ejecutable empaquetado src-tauri\target\release\trace.exe y autorizacion
explicita para usar el escritorio.

Ejemplo (solo cuando se autorice):
  powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File tests\uia\run-uia-tests.ps1 -AuthorizeDesktop
#>
[CmdletBinding()]
param(
    [string]$TraceExe = '',
    [string]$WorkRoot = '',
    [ValidateSet('All', 'OptIn', 'NoUia', 'Isolation', 'Degraded', 'DegradedStop', 'DegradedGeometry')]
    [string]$Scenario = 'All',
    [switch]$AuthorizeDesktop,
    [switch]$KeepArtifacts
)

$ErrorActionPreference = 'Stop'

if (-not $AuthorizeDesktop) {
    Write-Host 'NO EJECUTADO: estas pruebas funcionales usan ventanas sinteticas, UIA y SendInput sobre el escritorio.'
    Write-Host 'No se cargo ningun ensamblado de automatizacion, no se abrio ninguna ventana y no se envio ninguna entrada.'
    Write-Host 'Cuando se autorice, repite el comando con -AuthorizeDesktop.'
    exit 2
}

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'Estas pruebas solo se ejecutan en Windows.'
}
if ($PSVersionTable.PSVersion.Major -ge 6) {
    throw 'Ejecuta este script con Windows PowerShell 5.1 (powershell.exe -STA -AuthorizeDesktop).'
}
if ([Threading.Thread]::CurrentThread.GetApartmentState() -ne [Threading.ApartmentState]::STA) {
    throw 'Ejecuta este script en un hilo STA (powershell.exe -STA -AuthorizeDesktop).'
}

if ([string]::IsNullOrWhiteSpace($TraceExe)) {
    $TraceExe = Join-Path $PSScriptRoot '..\..\src-tauri\target\release\trace.exe'
}
$script:TracePath = [IO.Path]::GetFullPath($TraceExe)
if (-not (Test-Path -LiteralPath $script:TracePath -PathType Leaf)) {
    throw "No existe el ejecutable empaquetado: $($script:TracePath)"
}

$syntheticSource = Join-Path $PSScriptRoot 'synthetic-window.cs'
$script:ValidatorPath = Join-Path $PSScriptRoot 'validate-uia-session.ps1'
if (-not (Test-Path -LiteralPath $syntheticSource -PathType Leaf)) {
    throw "No existe el codigo de la ventana sintetica: $syntheticSource"
}
if (-not (Test-Path -LiteralPath $script:ValidatorPath -PathType Leaf)) {
    throw "No existe el validador de bundles: $($script:ValidatorPath)"
}

$cscCandidates = @(
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'),
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe')
)
$csc = $cscCandidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if (-not $csc) {
    throw 'No se encontro csc.exe de .NET Framework 4.x para compilar la ventana sintetica.'
}

if ([string]::IsNullOrWhiteSpace($WorkRoot)) {
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
    $suffix = [Guid]::NewGuid().ToString('N').Substring(0, 6)
    $WorkRoot = Join-Path $env:TEMP "TRACE-007-uia-tests\$stamp-$suffix"
}
$script:WorkRoot = [IO.Path]::GetFullPath($WorkRoot)
[void][IO.Directory]::CreateDirectory($script:WorkRoot)
$script:FixtureExe = Join-Path $script:WorkRoot 'TraceUiaSynthetic.exe'
$script:TargetExeName = 'TraceUiaSynthetic.exe'
$script:DummyForbidden = @('Dato ficticio visible', 'ClaveFicticia-007')
$script:CreatedProcesses = New-Object System.Collections.ArrayList

Write-Host "Directorio temporal de artefactos: $($script:WorkRoot)"
Write-Host 'Compilando ventana sintetica propia (sin ejecutarla)...'
& $csc /nologo /target:winexe /out:$script:FixtureExe /r:System.Windows.Forms.dll /r:System.Drawing.dll $syntheticSource
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $script:FixtureExe -PathType Leaf)) {
    throw 'No se pudo compilar la ventana sintetica propia.'
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public sealed class UiaVisibleRectInfo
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

public static class UiaWinNative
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

    public static UiaVisibleRectInfo GetVisibleRect(IntPtr hwnd)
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
                UiaVisibleRectInfo info = new UiaVisibleRectInfo();
                info.Left = window.Left + (int)left;
                info.Top = window.Top + (int)top;
                info.Width = (int)width;
                info.Height = (int)height;
                return info;
            }
        }
        UiaVisibleRectInfo fallback = new UiaVisibleRectInfo();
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

[UiaWinNative]::MakeDpiAware()

$script:Passed = 0
$script:Failed = 0
$script:Failures = New-Object System.Collections.ArrayList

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
    param([bool]$Condition, [string]$Name, [string]$Detail = '')
    if ($Condition) {
        Add-Pass $Name
        return
    }
    Add-Fail $Name $Detail
}

function Require-That {
    param([bool]$Condition, [string]$Name, [string]$Detail = '')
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
        [int]$TimeoutMs = 12000,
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
    if ($lastError) { $suffix = " Ultimo error: $lastError" }
    throw "Tiempo de espera agotado para $Description.$suffix"
}

function Stop-OwnProcess {
    param($Process)
    if ($null -eq $Process) { return }
    try {
        $Process.Refresh()
        if ($Process.HasExited) { return }
        try {
            if ($Process.CloseMainWindow()) {
                if ($Process.WaitForExit(2500)) { return }
            }
        } catch {
        }
        $Process.Refresh()
        if (-not $Process.HasExited) {
            $Process.Kill()
            [void]$Process.WaitForExit(4000)
        }
    } catch {
    }
}

function New-UIACondition {
    param([System.Windows.Automation.AutomationProperty]$Property, [object]$Value)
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

function Find-ByAutomationId {
    param($Root, [string]$AutomationId)
    $condition = New-UIACondition ([System.Windows.Automation.AutomationElement]::AutomationIdProperty) $AutomationId
    return $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-InteractionCard {
    param($TraceRoot)
    return Find-ByTypeAndName $TraceRoot 'Sesión manual' ([System.Windows.Automation.ControlType]::Group)
}

function Get-CardNames {
    param($Card)
    $all = $Card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $names = New-Object System.Collections.ArrayList
    for ($i = 0; $i -lt $all.Count; $i++) {
        $value = $all.Item($i).Current.Name
        if (-not [string]::IsNullOrWhiteSpace($value)) {
            [void]$names.Add($value.Trim())
        }
    }
    return $names.ToArray()
}

function Get-CardText {
    param($Card)
    return ((Get-CardNames $Card) -join "`n")
}

function Get-CardStats {
    param($Card)
    if ($null -eq $Card) { return $null }
    $flat = ((Get-CardNames $Card) -join ' ') -replace '\s+', ' '
    $stats = [pscustomobject]@{
        Clicks = $null
        Screenshots = $null
        UiaCaptured = $null
        UiaDegraded = $null
        HasUia = ($flat -match 'UIA:')
        Text = $flat
    }
    if ($flat -match '(\d+)\s+clics?\b') { $stats.Clicks = [int]$matches[1] }
    if ($flat -match '(\d+)\s+capturas?\b') { $stats.Screenshots = [int]$matches[1] }
    if ($flat -match 'UIA:\s*(\d+)\s+con control\D+(\d+)\s+degradadas') {
        $stats.UiaCaptured = [int]$matches[1]
        $stats.UiaDegraded = [int]$matches[2]
    }
    return $stats
}

function Wait-CardStats {
    param(
        $TraceRoot,
        [int]$Clicks = -1,
        [int]$Screenshots = -1,
        [int]$UiaCaptured = -1,
        [int]$UiaDegraded = -1,
        [switch]$ExpectNoUia,
        [int]$TimeoutMs = 9000,
        [string]$Label = ''
    )
    try {
        return Wait-Until {
            $card = Get-InteractionCard $TraceRoot
            if (-not $card) { return $null }
            $stats = Get-CardStats $card
            if ($null -eq $stats) { return $null }
            if ($Clicks -ge 0 -and $stats.Clicks -ne $Clicks) { return $null }
            if ($Screenshots -ge 0 -and $stats.Screenshots -ne $Screenshots) { return $null }
            if ($UiaCaptured -ge 0 -and $stats.UiaCaptured -ne $UiaCaptured) { return $null }
            if ($UiaDegraded -ge 0 -and $stats.UiaDegraded -ne $UiaDegraded) { return $null }
            if ($ExpectNoUia -and $stats.HasUia) { return $null }
            return $stats
        } $TimeoutMs "$Label contadores solicitados"
    } catch {
        $latestCard = Get-InteractionCard $TraceRoot
        $latestText = if ($latestCard) { (Get-CardStats $latestCard).Text } else { 'tarjeta ausente' }
        throw "$($_.Exception.Message) [estado visible: $latestText]"
    }
}

function Wait-CardText {
    param($TraceRoot, [string]$Needle, [int]$TimeoutMs = 9000, [string]$Label = '')
    return Wait-Until {
        $card = Get-InteractionCard $TraceRoot
        if (-not $card) { return $null }
        $text = Get-CardText $card
        if ($text.Contains($Needle)) { return $text }
        return $null
    } $TimeoutMs "$Label texto [$Needle] en Sesión manual"
}

function Find-CardButton {
    param($Card, [string]$Name)
    return Find-ByTypeAndName $Card $Name ([System.Windows.Automation.ControlType]::Button)
}

function Wait-CardButtonEnabled {
    param($TraceRoot, [string]$ButtonName, [int]$TimeoutMs = 8000, [string]$Label = '')
    return Wait-Until {
        $card = Get-InteractionCard $TraceRoot
        if (-not $card) { return $null }
        $button = Find-CardButton $card $ButtonName
        if ($button -and $button.Current.IsEnabled) { return $button }
        return $null
    } $TimeoutMs "$Label boton [$ButtonName] habilitado"
}

function Invoke-ButtonPattern {
    param($Button)
    $pattern = $Button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
}

function Get-UiaCheckbox {
    param($Card)
    $condition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty) ([System.Windows.Automation.ControlType]::CheckBox)
    return $Card.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-CheckboxState {
    param($Checkbox)
    $pattern = $Checkbox.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    return [string]$pattern.Current.ToggleState
}

function Set-UiaCheckbox {
    param($Card, [bool]$Enabled)
    $checkbox = Get-UiaCheckbox $Card
    Require-That ($null -ne $checkbox) 'casilla UIA presente en Sesión manual'
    $pattern = $checkbox.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $currentOn = ($pattern.Current.ToggleState -eq [System.Windows.Automation.ToggleState]::On)
    if ($currentOn -ne $Enabled) {
        $pattern.Toggle()
    }
}

function Open-FolderDialogAndPick {
    param($TraceRoot, [int]$TracePid, [string]$Destination, [string]$Label)
    $button = Wait-CardButtonEnabled $TraceRoot 'Elegir carpeta' 8000 $Label
    Invoke-ButtonPattern $button

    $dialog = Wait-Until {
        $ownWindows = @([UiaWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [UiaWinNative]::ClassOf($_) -eq '#32770' })
        if ($ownWindows.Count -gt 0) { return $ownWindows[0] }
        return $null
    } 15000 "$Label dialogo nativo de carpeta de TRACE"
    Start-Sleep -Milliseconds 700

    $dialogRoot = [System.Windows.Automation.AutomationElement]::FromHandle($dialog)
    $edit = Wait-Until {
        $idCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::AutomationIdProperty) '1152'
        $classCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ClassNameProperty) 'Edit'
        $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@($idCondition, $classCondition))
        return $dialogRoot.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
    } 10000 "$Label campo Carpeta del selector nativo"
    $useButton = Wait-Until { return Find-ByName $dialogRoot 'Usar esta carpeta' } 10000 "$Label boton Usar esta carpeta"
    $editHwnd = [IntPtr]$edit.Current.NativeWindowHandle
    $useHwnd = [IntPtr]$useButton.Current.NativeWindowHandle
    Require-That ($editHwnd -ne [IntPtr]::Zero) "$Label selector nativo: campo Carpeta con HWND"
    Require-That ($useHwnd -ne [IntPtr]::Zero) "$Label selector nativo: boton Usar esta carpeta con HWND"

    [UiaWinNative]::SendMessageText($editHwnd, 0x000C, [IntPtr]::Zero, $Destination) | Out-Null
    Start-Sleep -Milliseconds 250
    [UiaWinNative]::SendMessageInt($useHwnd, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null

    Wait-Until {
        $remaining = @([UiaWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [UiaWinNative]::ClassOf($_) -eq '#32770' })
        return ($remaining.Count -eq 0)
    } 10000 "$Label cierre del dialogo de carpeta" | Out-Null
    Start-Sleep -Milliseconds 350
    $shown = Wait-CardText $TraceRoot $Destination 8000 $Label
    Assert-That ($null -ne $shown) "$Label destino visible en TRACE"
}

function Start-SyntheticWindow {
    param([string]$Mode, [int]$X, [int]$Y, [int]$Width, [int]$Height, [string]$Tag = '')
    $arguments = @($Mode, "$X", "$Y", "$Width", "$Height", $Tag)
    $process = Start-Process -FilePath $script:FixtureExe -ArgumentList $arguments -PassThru
    [void]$script:CreatedProcesses.Add($process)
    $expectedTitle = if ($Mode -eq 'overlay') {
        'TRACE-SINTETICO-SUPERPUESTO-007 Ficticio'
    } elseif ($Mode -eq 'target') {
        'TRACE-SINTETICO-UIA-007' + $Tag + ' Cliente Ficticio'
    } else {
        'TRACE-SINTETICO-AJENA-007' + $Tag + ' Ficticio'
    }
    $hwnd = Wait-Until {
        $process.Refresh()
        if ($process.HasExited) { throw "La ventana sintetica $Mode termino antes de aparecer." }
        foreach ($candidate in [UiaWinNative]::TopLevelForPid([uint32]$process.Id)) {
            if (-not [UiaWinNative]::IsWindowVisible($candidate)) { continue }
            if ([UiaWinNative]::TitleOf($candidate) -eq $expectedTitle) { return $candidate }
        }
        return $null
    } 10000 "ventana sintetica $Mode"
    if ($null -eq $hwnd -or $hwnd -eq [IntPtr]::Zero) { throw "No se encontro la ventana sintetica $Mode." }
    return [pscustomobject]@{
        Process = $process
        Pid = [uint32]$process.Id
        Hwnd = $hwnd
        Title = [UiaWinNative]::TitleOf($hwnd)
        Mode = $Mode
    }
}

function Start-TraceApp {
    $process = Start-Process -FilePath $script:TracePath -PassThru
    [void]$script:CreatedProcesses.Add($process)
    $hwnd = Wait-Until {
        $process.Refresh()
        if ($process.HasExited) { throw 'TRACE termino antes de mostrar la ventana principal.' }
        foreach ($candidate in [UiaWinNative]::TopLevelForPid([uint32]$process.Id)) {
            if (-not [UiaWinNative]::IsWindowVisible($candidate)) { continue }
            if ([UiaWinNative]::ClassOf($candidate) -eq 'Tauri Window') { return $candidate }
        }
        return $null
    } 20000 'ventana principal de TRACE'
    if ($null -eq $hwnd -or $hwnd -eq [IntPtr]::Zero) { throw 'No se encontro la ventana principal de TRACE.' }
    $script:ActiveTracePid = [int]$process.Id
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    return [pscustomobject]@{
        Process = $process
        Pid = [int]$process.Id
        Hwnd = $hwnd
        Root = $root
        Title = [UiaWinNative]::TitleOf($hwnd)
    }
}

function Select-TraceWindowRow {
    param($TraceRoot, [string]$Title, [uint32]$ProcessId, [string]$Label)
    $rowName = "$Title $($script:TargetExeName) PID $ProcessId"
    $row = $null
    try {
        $row = Wait-Until {
            return Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
        } 9000 "$Label fila de ventana sintetica en TRACE"
    } catch {
        $refresh = Find-ByName $TraceRoot 'Actualizar la lista de ventanas'
        if ($refresh) {
            try { Invoke-ButtonPattern $refresh } catch {}
            Start-Sleep -Milliseconds 350
        }
        try {
            $row = Wait-Until {
                return Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
            } 12000 "$Label fila de ventana sintetica en TRACE"
        } catch {
            $allTraceNodes = $TraceRoot.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
            $countExe = 0
            $countTitle = 0
            $countPid = 0
            for ($i = 0; $i -lt $allTraceNodes.Count; $i++) {
                $nodeName = [string]$allTraceNodes.Item($i).Current.Name
                if ($nodeName.Contains($script:TargetExeName)) { $countExe++ }
                if ($nodeName.Contains($Title)) { $countTitle++ }
                if ($nodeName.Contains("PID $ProcessId")) { $countPid++ }
            }
            $alive = $false
            try { $alive = [bool](Get-Process -Id ([int]$ProcessId) -ErrorAction Stop) } catch {}
            throw "$($_.Exception.Message) [objetivoVivo=$alive nodosTRACE=$($allTraceNodes.Count) conExe=$countExe conTitulo=$countTitle conPid=$countPid]"
        }
    }
    Require-That ($null -ne $row) "$Label TRACE enumera la ventana sintetica" $rowName
    try {
        $row.GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    } catch {
    }
    Start-Sleep -Milliseconds 200
    $fresh = Wait-Until {
        return Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
    } 4000 "$Label fila refrescada"
    try {
        $fresh.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    } catch {
        $fresh.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    }
    $selected = Wait-Until {
        $current = Find-ByTypeAndName $TraceRoot $rowName ([System.Windows.Automation.ControlType]::Button)
        if (-not $current) { return $null }
        try {
            if ($current.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Current.IsSelected) { return $current }
        } catch {
        }
        try {
            if ($current.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq [System.Windows.Automation.ToggleState]::On) { return $current }
        } catch {
        }
        return $null
    } 8000 "$Label seleccion de la ventana sintetica"
    Assert-That ($null -ne $selected) "$Label ventana sintetica objetivo seleccionada"
    return $selected
}

function Get-VisibleRectOrFail {
    param([IntPtr]$Hwnd, [string]$Label)
    $rect = [UiaWinNative]::GetVisibleRect($Hwnd)
    Require-That ($null -ne $rect -and $rect.Width -gt 0 -and $rect.Height -gt 0) "$Label rectangulo visible del objetivo" "$rect"
    return $rect
}

function Test-SameRect {
    param($A, $B)
    return ($A.Left -eq $B.Left -and $A.Top -eq $B.Top -and $A.Width -eq $B.Width -and $A.Height -eq $B.Height)
}

function Get-SyntheticControlElement {
    param($Synthetic, [string]$AutomationId, [string]$FallbackName, [string]$ControlTypeLabel)
    $root = [System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Synthetic.Hwnd)
    if (-not [string]::IsNullOrEmpty($AutomationId)) {
        $element = Find-ByAutomationId $root $AutomationId
        if ($element) { return $element }
    }
    # El cliente UIA de Windows PowerShell expone los controles WinForms por el
    # puente MSAA como Pane con el HWND en AutomationId; el motor nativo de
    # TRACE recibe el AutomationId y tipo reales. Para pulsar la ventana
    # sintetica propia localizamos los controles por nombre o clase.
    if ($AutomationId -eq 'txtNombre' -or $AutomationId -eq 'txtClave') {
        $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $edits = New-Object System.Collections.ArrayList
        for ($i = 0; $i -lt $all.Count; $i++) {
            $candidate = $all.Item($i)
            if ([string]$candidate.Current.ClassName -match '(?i)\.EDIT(?:\.|$)') {
                [void]$edits.Add($candidate)
            }
        }
        $ordered = @($edits | Sort-Object { $_.Current.BoundingRectangle.Top })
        if ($AutomationId -eq 'txtNombre' -and $ordered.Count -ge 1) { return $ordered[0] }
        if ($AutomationId -eq 'txtClave' -and $ordered.Count -ge 2) { return $ordered[1] }
    }
    if (-not [string]::IsNullOrEmpty($FallbackName)) {
        $nameCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::NameProperty) $FallbackName
        $element = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $nameCondition)
        if ($element) { return $element }
    }
    throw "No se encontro control sintetico [$AutomationId] / [$FallbackName] en la ventana propia."
}

function Invoke-SyntheticControlClick {
    param(
        $Synthetic,
        [string]$AutomationId,
        [string]$FallbackName,
        [string]$ControlTypeLabel,
        [ValidateSet('left', 'right')][string]$Button = 'left',
        [string]$Label
    )
    $element = Get-SyntheticControlElement $Synthetic $AutomationId $FallbackName $ControlTypeLabel
    $bounds = $element.Current.BoundingRectangle
    Require-That ($bounds.Width -gt 0 -and $bounds.Height -gt 0) "$Label control sintetico con rectangulo visible"
    $x = [int][Math]::Round(($bounds.Left + $bounds.Right) / 2.0)
    $y = [int][Math]::Round(($bounds.Top + $bounds.Bottom) / 2.0)

    $hwnd = [IntPtr]$Synthetic.Hwnd
    $syntheticPid = [uint32]$Synthetic.Pid
    if (-not [UiaWinNative]::IsWindow($hwnd) -or
        [UiaWinNative]::PidOf($hwnd) -ne $syntheticPid -or
        -not [UiaWinNative]::IsWindowVisible($hwnd) -or
        [UiaWinNative]::IsIconic($hwnd)) {
        throw "Entrada abortada ($Label): la ventana sintetica propia no esta disponible."
    }
    $rect = Get-VisibleRectOrFail $hwnd $Label
    if ($x -lt $rect.Left -or $y -lt $rect.Top -or $x -ge ($rect.Left + $rect.Width) -or $y -ge ($rect.Top + $rect.Height)) {
        throw "Entrada abortada ($Label): el centro del control queda fuera del rectangulo visible del objetivo."
    }
    if ([UiaWinNative]::ForegroundRoot() -ne $hwnd) {
        [void][UiaWinNative]::ActivateWindow($hwnd)
        Start-Sleep -Milliseconds 50
    }
    if ([UiaWinNative]::ForegroundRoot() -ne $hwnd) {
        throw "Entrada abortada ($Label): la ventana sintetica propia no pudo pasar a primer plano."
    }
    $hit = [IntPtr]::Zero
    for ($attempt = 0; $attempt -lt 3; $attempt++) {
        $hit = [UiaWinNative]::PointWindow($x, $y)
        if ($hit -ne [IntPtr]::Zero -and [UiaWinNative]::RootOf($hit) -eq $hwnd -and [UiaWinNative]::PidOf($hit) -eq $syntheticPid) {
            break
        }
        if ($attempt -lt 2) {
            [void][UiaWinNative]::ActivateWindow($hwnd)
            Start-Sleep -Milliseconds 80
            if ([UiaWinNative]::ForegroundRoot() -ne $hwnd) { break }
        }
    }
    if ($hit -eq [IntPtr]::Zero -or [UiaWinNative]::RootOf($hit) -ne $hwnd -or [UiaWinNative]::PidOf($hit) -ne $syntheticPid) {
        $hitPid = 0
        if ($hit -ne [IntPtr]::Zero) { $hitPid = [UiaWinNative]::PidOf($hit) }
        $hitEsTrace = ($hitPid -ne 0 -and $hitPid -eq $script:ActiveTracePid)
        $detail = "punto=($x,$y) rect=($($rect.Left),$($rect.Top),$($rect.Width),$($rect.Height)) hitCero=$($hit -eq [IntPtr]::Zero) raizCoincide=$([UiaWinNative]::RootOf($hit) -eq $hwnd) pidCoincide=$($hitPid -eq $syntheticPid) primerPlanoCoincide=$([UiaWinNative]::ForegroundRoot() -eq $hwnd) hitEsTrace=$hitEsTrace"
        throw "Entrada abortada ($Label): el punto no pertenece a la ventana sintetica propia [$detail]."
    }
    $currentRect = [UiaWinNative]::GetVisibleRect($hwnd)
    if ($null -eq $currentRect -or -not (Test-SameRect $currentRect $rect)) {
        throw "Entrada abortada ($Label): la ventana sintetica cambio de rectangulo antes del clic."
    }
    $relX = $x - $rect.Left
    $relY = $y - $rect.Top
    $controlRelX = [int][Math]::Round($bounds.Left - $rect.Left)
    $controlRelY = [int][Math]::Round($bounds.Top - $rect.Top)
    $automationName = [string]$element.Current.Name
    $rc = [UiaWinNative]::ClickAt($x, $y, ($Button -eq 'right'), $hwnd, $syntheticPid)
    if ($rc -ne 0) {
        throw "Fallo SendInput ($Label): codigo $rc objetivo=($x,$y) cursor=($([UiaWinNative]::LastCursorX),$([UiaWinNative]::LastCursorY))"
    }
    return [pscustomobject]@{
        Label = $Label
        Button = $Button
        ScreenX = $x
        ScreenY = $y
        RelX = $relX
        RelY = $relY
        TargetWidth = $rect.Width
        TargetHeight = $rect.Height
        ControlRelX = $controlRelX
        ControlRelY = $controlRelY
        ControlWidth = [int][Math]::Round($bounds.Width)
        ControlHeight = [int][Math]::Round($bounds.Height)
        AutomationId = $AutomationId
        AutomationName = $automationName
    }
}

function Invoke-OverlayClick {
    param($Overlay, [int]$RelX, [int]$RelY, [string]$Label)
    $hwnd = [IntPtr]$Overlay.Hwnd
    $overlayPid = [uint32]$Overlay.Pid
    $rect = Get-VisibleRectOrFail $hwnd $Label
    $x = $rect.Left + $RelX
    $y = $rect.Top + $RelY
    if (-not [UiaWinNative]::IsWindowVisible($hwnd) -or [UiaWinNative]::IsIconic($hwnd)) {
        throw "Entrada abortada ($Label): la superpuesta sintetica no esta visible."
    }
    if ([UiaWinNative]::ForegroundRoot() -ne $hwnd) {
        [void][UiaWinNative]::ActivateWindow($hwnd)
        Start-Sleep -Milliseconds 50
    }
    if ([UiaWinNative]::ForegroundRoot() -ne $hwnd) {
        throw "Entrada abortada ($Label): la superpuesta sintetica no pudo pasar a primer plano."
    }
    $hit = [UiaWinNative]::PointWindow($x, $y)
    if ($hit -eq [IntPtr]::Zero -or [UiaWinNative]::RootOf($hit) -ne $hwnd -or [UiaWinNative]::PidOf($hit) -ne $overlayPid) {
        throw "Entrada abortada ($Label): el punto no pertenece a la superpuesta sintetica propia."
    }
    $rc = [UiaWinNative]::ClickAt($x, $y, $false, $hwnd, $overlayPid)
    if ($rc -ne 0) {
        throw "Fallo SendInput ($Label): codigo $rc"
    }
    return [pscustomobject]@{ Label = $Label; X = $x; Y = $y }
}

function Get-BundleDirs {
    param([string]$Destination)
    if (-not (Test-Path -LiteralPath $Destination -PathType Container)) { return @() }
    return @(Get-ChildItem -LiteralPath $Destination -Directory -Filter 'TRACE-*' -ErrorAction SilentlyContinue | Sort-Object Name)
}

function Start-UiaTestSession {
    param($Trace, $Target, [string]$Destination, [bool]$EnableUia, [string]$Label)
    [void][IO.Directory]::CreateDirectory($Destination)
    Select-TraceWindowRow $Trace.Root $Target.Title $Target.Pid $Label | Out-Null
    Open-FolderDialogAndPick $Trace.Root $Trace.Pid $Destination $Label

    $card = Get-InteractionCard $Trace.Root
    Require-That ($null -ne $card) "$Label tarjeta Sesión manual presente"
    $cardText = Get-CardText $card
    Assert-That ($cardText.IndexOf('UI Automation (opcional, opt-in)', [StringComparison]::OrdinalIgnoreCase) -ge 0) "$Label casilla y etiqueta UIA visibles"
    Assert-That ($cardText.Contains('Desactivado por defecto')) "$Label ayuda opt-in desactivado por defecto visible"

    $checkbox = Get-UiaCheckbox $card
    Require-That ($null -ne $checkbox) "$Label casilla UIA localizable"
    Assert-That ((Get-CheckboxState $checkbox) -eq 'Off') "$Label casilla UIA desmarcada por defecto"
    Assert-That ($checkbox.Current.IsEnabled) "$Label casilla UIA habilitada en reposo"
    if ($EnableUia) {
        Set-UiaCheckbox $card $true
        Assert-That ((Get-CheckboxState (Get-UiaCheckbox (Get-InteractionCard $Trace.Root))) -eq 'On') "$Label casilla UIA activada por opt-in"
    }

    $startButton = Wait-CardButtonEnabled $Trace.Root 'Iniciar sesión manual' 8000 $Label
    Invoke-ButtonPattern $startButton
    $runningText = Wait-CardText $Trace.Root 'Grabando sesión manual' 10000 $Label
    Assert-That ($null -ne $runningText) "$Label sesión manual en grabación"
    if ($EnableUia) {
        $initialStats = Wait-CardStats $Trace.Root -Clicks 0 -Screenshots 1 -UiaCaptured 0 -UiaDegraded 0 -TimeoutMs 10000 -Label $Label
        Assert-That ($initialStats.UiaCaptured -eq 0 -and $initialStats.UiaDegraded -eq 0) "$Label contadores UIA iniciales en cero"
    } else {
        $initialStats = Wait-CardStats $Trace.Root -Clicks 0 -Screenshots 1 -TimeoutMs 10000 -Label $Label
    }
    $activeCard = Get-InteractionCard $Trace.Root
    $activeCheckbox = Get-UiaCheckbox $activeCard
    Assert-That (-not $activeCheckbox.Current.IsEnabled) "$Label casilla UIA bloqueada durante la sesión"
    if (-not $EnableUia) {
        Assert-That ((Get-CheckboxState $activeCheckbox) -eq 'Off') "$Label casilla UIA sigue desmarcada sin opt-in"
        Assert-That (-not (Get-CardStats $activeCard).HasUia) "$Label sin bloque de contadores UIA en modo v0.2"
    }
    return [pscustomobject]@{ Card = $activeCard; Checkbox = $activeCheckbox }
}

function Stop-UiaTestSession {
    param($TraceRoot, [string]$Label)
    $button = Wait-CardButtonEnabled $TraceRoot 'Detener' 8000 $Label
    Invoke-ButtonPattern $button
    $stoppedText = Wait-CardText $TraceRoot 'Sesión detenida' 10000 $Label
    Assert-That ($null -ne $stoppedText) "$Label sesión detenida"
}

function Export-UiaTestBundle {
    param($TraceRoot, [string]$Destination, [string]$Label)
    $before = @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
    $button = Wait-CardButtonEnabled $TraceRoot 'Exportar evidencia' 8000 $Label
    Invoke-ButtonPattern $button
    $exportedText = Wait-CardText $TraceRoot 'Evidencia exportada' 12000 $Label
    Assert-That ($null -ne $exportedText) "$Label evidencia exportada visible en UI"
    $after = @(Get-BundleDirs $Destination)
    $newBundles = @($after | Where-Object { $before -notcontains $_.Name })
    Require-That ($newBundles.Count -eq 1) "$Label exportación crea exactamente un bundle nuevo" "nuevos=$($newBundles.Count) antes=$($before.Count) despues=$($after.Count)"
    return $newBundles[0]
}

function Invoke-BundleValidator {
    param([string]$BundleDirectory, [string]$Contract, [string]$Label)
    $previousPreference = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $script:ValidatorPath -BundlePath $BundleDirectory -ExpectedContract $Contract 2>&1
        $code = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousPreference
    }
    Assert-That ($code -eq 0) "$Label validador de contrato v$Contract acepta el bundle" (($output | Out-String).Trim())
}

function Assert-NoDummyLeak {
    param([string]$BundleDirectory, [string]$Label)
    foreach ($fileName in @('session.json', 'session.md')) {
        $path = Join-Path $BundleDirectory $fileName
        $raw = [IO.File]::ReadAllText($path, [Text.Encoding]::UTF8)
        $leak = $false
        foreach ($marker in $script:DummyForbidden) {
            if ($raw.Contains($marker)) { $leak = $true }
        }
        Assert-That (-not $leak) "$Label $fileName sin cadenas ficticias sensibles"
    }
}

function Read-SessionBundle {
    param([string]$BundleDirectory)
    $raw = [IO.File]::ReadAllText((Join-Path $BundleDirectory 'session.json'), [Text.Encoding]::UTF8)
    $markdown = [IO.File]::ReadAllText((Join-Path $BundleDirectory 'session.md'), [Text.Encoding]::UTF8)
    return [pscustomobject]@{ Raw = $raw; Markdown = $markdown; Doc = ($raw | ConvertFrom-Json) }
}

function Has-JsonProp {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $false }
    return ($null -ne $Object.PSObject.Properties[$Name])
}

function Get-JsonProp {
    param($Object, [string]$Name)
    if (-not (Has-JsonProp $Object $Name)) { return $null }
    return $Object.PSObject.Properties[$Name].Value
}

function Assert-V03EventGraph {
    param($Doc, [int]$ExpectedClicks, [string]$Label)
    $events = @($Doc.events)
    Assert-That ($events.Count -gt 0) "$Label línea temporal no vacía"
    $prev = [long]-1
    $clicks = New-Object System.Collections.ArrayList
    $observations = New-Object System.Collections.ArrayList
    $observationById = @{}
    $eventIndexById = @{}
    for ($i = 0; $i -lt $events.Count; $i++) {
        $wrapper = $events[$i]
        $id = [string]$wrapper.event_id
        Assert-That ($id -eq ('evt_{0:0000}' -f ($i + 1))) "$Label event_id secuencial en evento $i" $id
        $at = [long]$wrapper.at_ms
        Assert-That ($at -ge 0 -and $at -ge $prev) "$Label at_ms monotónico en evento $i"
        $prev = $at
        $eventIndexById[$id] = $i
        if ($wrapper.event.type -eq 'click') { [void]$clicks.Add($wrapper) }
        if ($wrapper.event.type -eq 'uia_observation') {
            [void]$observations.Add($wrapper)
            $observationById[$id] = $wrapper
        }
    }
    Assert-That ($clicks.Count -eq $ExpectedClicks) "$Label cantidad de clics esperada $ExpectedClicks" "obtenido=$($clicks.Count)"
    Assert-That ($observations.Count -eq $ExpectedClicks) "$Label una observación UIA por clic" "observaciones=$($observations.Count)"
    $markerKinds = @($events | Where-Object { $_.event.type -eq 'marker' } | ForEach-Object { [string]$_.event.kind })
    Assert-That ($markerKinds -contains 'start') "$Label marcador start presente"
    Assert-That ($markerKinds -contains 'end') "$Label marcador end presente"
    foreach ($click in $clicks) {
        $clickId = [string]$click.event_id
        $obsRef = [string]$click.event.uia_observation_id
        Assert-That ($observationById.ContainsKey($obsRef)) "$Label clic $clickId referencia observación existente" $obsRef
        if ($observationById.ContainsKey($obsRef)) {
            $obs = $observationById[$obsRef]
            Assert-That ([string]$obs.event.click_event_id -eq $clickId) "$Label observación $obsRef referencia recíproca al clic $clickId"
            Assert-That ([long]$obs.at_ms -ge [long]$click.at_ms) "$Label observación $obsRef no anterior al clic $clickId"
            Assert-That ([int]$eventIndexById[$obsRef] -gt [int]$eventIndexById[$clickId]) "$Label observación $obsRef posterior al clic en línea temporal"
        }
    }
    foreach ($obs in $observations) {
        $clickId = [string]$obs.event.click_event_id
        Assert-That ($eventIndexById.ContainsKey($clickId)) "$Label observación $($obs.event_id) referencia clic existente"
        if ($eventIndexById.ContainsKey($clickId)) {
            $clickWrapper = $events[[int]$eventIndexById[$clickId]]
            Assert-That ($clickWrapper.event.type -eq 'click') "$Label observación $($obs.event_id) referencia un evento click"
            Assert-That ([string]$clickWrapper.event.uia_observation_id -eq [string]$obs.event_id) "$Label observación $($obs.event_id) coincide con referencia del clic"
        }
    }
    return [pscustomobject]@{ Clicks = $clicks.ToArray(); Observations = $observations.ToArray(); Events = $events }
}

function Get-ObservationForClick {
    param($Graph, $Click)
    $ref = [string]$Click.event.uia_observation_id
    foreach ($obs in $Graph.Observations) {
        if ([string]$obs.event_id -eq $ref) { return $obs }
    }
    return $null
}

function Assert-Approx {
    param([int]$Actual, [int]$Expected, [int]$Tolerance, [string]$Name)
    Assert-That ([Math]::Abs($Actual - $Expected) -le $Tolerance) $Name "actual=$Actual esperado=$Expected tolerancia=$Tolerance"
}

function Assert-ControlRectApprox {
    param($Control, $ClickInfo, [string]$Label)
    Assert-That ($Control.rect.width -gt 0 -and $Control.rect.height -gt 0) "$Label rectángulo de control positivo"
    Assert-Approx ([int]$Control.rect.x) ([int]$ClickInfo.ControlRelX) 4 "$Label rect.x relativo al objetivo"
    Assert-Approx ([int]$Control.rect.y) ([int]$ClickInfo.ControlRelY) 4 "$Label rect.y relativo al objetivo"
    Assert-Approx ([int]$Control.rect.width) ([int]$ClickInfo.ControlWidth) 4 "$Label rect.width del control"
    Assert-Approx ([int]$Control.rect.height) ([int]$ClickInfo.ControlHeight) 4 "$Label rect.height del control"
}

function Get-NormalizedClearedRects {
    param([string]$Destination)
    return @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
}

# ---------------------------------------------------------------------------
# Escenarios
# ---------------------------------------------------------------------------

function Invoke-OptInScenario {
    Write-Section 'OptIn (v0.3 con opt-in, botón, editable y contraseña)'
    $target = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-optin'
    try {
        $target = Start-SyntheticWindow 'target' 80 80 620 460 'A'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $true 'OptIn' | Out-Null

        $c1 = Invoke-SyntheticControlClick $target 'btnGuardar' 'Guardar cambios' 'Button' 'left' 'OptIn clic boton guardar'
        Wait-CardStats $trace.Root -Clicks 1 -Screenshots 2 -UiaCaptured 1 -UiaDegraded 0 -Label 'OptIn clic 1' | Out-Null
        $c2 = Invoke-SyntheticControlClick $target 'btnCancelar' 'Cancelar operacion' 'Button' 'right' 'OptIn clic derecho boton cancelar'
        Wait-CardStats $trace.Root -Clicks 2 -Screenshots 3 -UiaCaptured 2 -UiaDegraded 0 -Label 'OptIn clic 2' | Out-Null
        $c3 = Invoke-SyntheticControlClick $target 'txtNombre' 'Campo nombre ficticio' 'Edit' 'left' 'OptIn clic campo editable'
        Wait-CardStats $trace.Root -Clicks 3 -Screenshots 4 -UiaCaptured 3 -UiaDegraded 0 -Label 'OptIn clic 3' | Out-Null
        $c4 = Invoke-SyntheticControlClick $target 'txtClave' 'Campo clave ficticio' 'Edit' 'left' 'OptIn clic campo contrasena'
        Wait-CardStats $trace.Root -Clicks 4 -Screenshots 5 -UiaCaptured 4 -UiaDegraded 0 -Label 'OptIn clic 4' | Out-Null

        $activeCardText = Get-CardText (Get-InteractionCard $trace.Root)
        Assert-That (-not $activeCardText.Contains('Alguna observación UIA se degradó')) 'OptIn sin aviso de degradación en flujo capturado'

        Stop-UiaTestSession $trace.Root 'OptIn'
        $dirsBeforeExport = @(Get-BundleDirs $destination)
        Assert-That ($dirsBeforeExport.Count -eq 0) 'OptIn detener no escribe bundles antes de exportar'

        $bundle = Export-UiaTestBundle $trace.Root $destination 'OptIn'
        $exportedText = Wait-CardText $trace.Root 'UIA 4/4' 6000 'OptIn resumen exportado'
        Assert-That ($null -ne $exportedText) 'OptIn resumen exportado muestra UIA 4/4'
        Invoke-BundleValidator $bundle.FullName '0.3' 'OptIn'
        Assert-NoDummyLeak $bundle.FullName 'OptIn'

        $session = Read-SessionBundle $bundle.FullName
        Assert-That ($session.Doc.contract_version -eq '0.3') 'OptIn contrato 0.3'
        Assert-That ($session.Doc.uia_policy.opt_in -eq $true) 'OptIn uia_policy.opt_in true'
        Assert-That ($session.Doc.uia_policy.target_scope -eq 'target_window_and_pid') 'OptIn ámbito ventana/PID objetivo'
        Assert-That ($session.Raw -notmatch '"(?:value|screen_x|screen_y|absolute_x|absolute_y)"') 'OptIn sin value ni coordenadas absolutas en JSON'
        Assert-That (-not $session.Raw.Contains('"name": "Campo nombre ficticio"')) 'OptIn no exporta nombre accesible de editable'
        Assert-That (-not $session.Raw.Contains('"name": "Campo clave ficticio"')) 'OptIn no exporta nombre accesible de contraseña'

        $graph = Assert-V03EventGraph $session.Doc 4 'OptIn'
        Assert-That ($graph.Observations.Count -eq 4) 'OptIn cuatro observaciones UIA'
        foreach ($obs in $graph.Observations) {
            Assert-That ([string]$obs.event.status -eq 'captured') "OptIn observación $($obs.event_id) capturada"
            Assert-That (Has-JsonProp $obs.event 'control') "OptIn observación $($obs.event_id) incluye control"
        }

        $click1 = $graph.Clicks[0]
        $obs1 = Get-ObservationForClick $graph $click1
        Assert-That ($click1.event.button -eq 'left') 'OptIn clic 1 es izquierdo'
        Assert-That ($click1.event.hit -eq 'child') 'OptIn clic 1 cae en hijo del objetivo'
        Assert-Approx ([int]$click1.event.x) ([int]$c1.RelX) 4 'OptIn clic 1 x relativa'
        Assert-Approx ([int]$click1.event.y) ([int]$c1.RelY) 4 'OptIn clic 1 y relativa'
        Assert-Approx ([int]$click1.event.target_width) ([int]$c1.TargetWidth) 2 'OptIn clic 1 ancho objetivo'
        Assert-Approx ([int]$click1.event.target_height) ([int]$c1.TargetHeight) 2 'OptIn clic 1 alto objetivo'
        Assert-That ($click1.event.after_capture.status -eq 'linked') 'OptIn clic 1 con captura posterior vinculada'
        $control1 = $obs1.event.control
        Assert-That ($control1.control_type -eq 'Button') 'OptIn control 1 tipo Button'
        Assert-That ($control1.automation_id -eq 'btnGuardar') 'OptIn control 1 AutomationId btnGuardar'
        Assert-That ($control1.name -eq 'Guardar cambios') 'OptIn control 1 nombre seguro Guardar cambios'
        Assert-That (-not (Has-JsonProp $control1 'name_omitted')) 'OptIn control 1 botón sin name_omitted'
        Assert-That ($control1.state.enabled -eq $true) 'OptIn control 1 habilitado'
        Assert-ControlRectApprox $control1 $c1 'OptIn control 1'

        $click2 = $graph.Clicks[1]
        $obs2 = Get-ObservationForClick $graph $click2
        Assert-That ($click2.event.button -eq 'right') 'OptIn clic 2 es derecho'
        Assert-Approx ([int]$click2.event.x) ([int]$c2.RelX) 4 'OptIn clic 2 x relativa'
        Assert-Approx ([int]$click2.event.y) ([int]$c2.RelY) 4 'OptIn clic 2 y relativa'
        $control2 = $obs2.event.control
        Assert-That ($control2.control_type -eq 'Button') 'OptIn control 2 tipo Button'
        Assert-That ($control2.automation_id -eq 'btnCancelar') 'OptIn control 2 AutomationId btnCancelar'
        Assert-That ($control2.name -eq 'Cancelar operacion') 'OptIn control 2 nombre seguro Cancelar operacion'
        Assert-ControlRectApprox $control2 $c2 'OptIn control 2'

        $click3 = $graph.Clicks[2]
        $obs3 = Get-ObservationForClick $graph $click3
        $control3 = $obs3.event.control
        Assert-That ($control3.control_type -eq 'Edit') 'OptIn control 3 tipo Edit'
        Assert-That (-not (Has-JsonProp $control3 'name')) 'OptIn control 3 editable sin nombre'
        Assert-That ($control3.name_omitted -eq 'editable_field') 'OptIn control 3 name_omitted editable_field'
        Assert-That ($control3.automation_id -eq 'txtNombre') 'OptIn control 3 AutomationId txtNombre'
        Assert-That (-not (Has-JsonProp $control3 'value')) 'OptIn control 3 sin campo value'
        Assert-ControlRectApprox $control3 $c3 'OptIn control 3'

        $click4 = $graph.Clicks[3]
        $obs4 = Get-ObservationForClick $graph $click4
        $control4 = $obs4.event.control
        Assert-That ($control4.control_type -eq 'Edit') 'OptIn control 4 tipo Edit'
        Assert-That (-not (Has-JsonProp $control4 'name')) 'OptIn control 4 contraseña sin nombre'
        Assert-That ($control4.name_omitted -eq 'password_field') 'OptIn control 4 name_omitted password_field'
        Assert-That ($control4.automation_id -eq 'txtClave') 'OptIn control 4 AutomationId txtClave'
        Assert-That (-not (Has-JsonProp $control4 'value')) 'OptIn control 4 sin campo value'
        Assert-ControlRectApprox $control4 $c4 'OptIn control 4'
        Assert-That ($session.Markdown.Contains('**Estado UIA:** capturado')) 'OptIn Markdown muestra estado UIA capturado'
        Assert-That ($session.Markdown.Contains('password_field')) 'OptIn Markdown muestra omisión password_field'
        Assert-That ($session.Markdown.Contains('editable_field')) 'OptIn Markdown muestra omisión editable_field'

        $newSessionButton = Wait-CardButtonEnabled $trace.Root 'Nueva sesión' 6000 'OptIn nueva sesión'
        Invoke-ButtonPattern $newSessionButton
        Wait-CardText $trace.Root 'Disponible' 6000 'OptIn vuelta a reposo' | Out-Null
        $resetOff = Wait-Until {
            $resetCard = Get-InteractionCard $trace.Root
            if (-not $resetCard) { return $false }
            $resetCheckbox = Get-UiaCheckbox $resetCard
            if (-not $resetCheckbox) { return $false }
            return ((Get-CheckboxState $resetCheckbox) -eq 'Off')
        } 5000 'OptIn casilla UIA Off tras nueva sesión'
        Assert-That ($resetOff -eq $true) 'OptIn casilla UIA vuelve a Off tras nueva sesión'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
    }
}

function Invoke-NoUiaScenario {
    Write-Section 'NoUia (sin opt-in permanece v0.2 sin datos UIA)'
    $target = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-nouia'
    try {
        $target = Start-SyntheticWindow 'target' 80 80 620 460 'N'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $false 'NoUia' | Out-Null

        $c1 = Invoke-SyntheticControlClick $target 'btnGuardar' 'Guardar cambios' 'Button' 'left' 'NoUia clic boton guardar'
        Wait-CardStats $trace.Root -Clicks 1 -ExpectNoUia -Label 'NoUia clic 1' | Out-Null
        $c2 = Invoke-SyntheticControlClick $target 'btnCancelar' 'Cancelar operacion' 'Button' 'right' 'NoUia clic derecho boton cancelar'
        Wait-CardStats $trace.Root -Clicks 2 -Screenshots 3 -ExpectNoUia -Label 'NoUia clic 2' | Out-Null
        $activeText = Get-CardText (Get-InteractionCard $trace.Root)
        Assert-That (-not ($activeText -match 'UIA:|degradadas')) 'NoUia sin contadores UIA durante sesión'

        Stop-UiaTestSession $trace.Root 'NoUia'
        Assert-That (@(Get-BundleDirs $destination).Count -eq 0) 'NoUia detener no escribe bundles antes de exportar'
        $bundle = Export-UiaTestBundle $trace.Root $destination 'NoUia'
        $exportedCard = Get-CardText (Get-InteractionCard $trace.Root)
        Assert-That (-not ($exportedCard -match 'UIA\s+\d+/\d+')) 'NoUia resumen exportado sin contadores UIA'
        Invoke-BundleValidator $bundle.FullName '0.2' 'NoUia'

        $session = Read-SessionBundle $bundle.FullName
        Assert-That ($session.Doc.contract_version -eq '0.2') 'NoUia contrato 0.2'
        Assert-That ($session.Raw -notmatch '"(?:uia_policy|uia_observation|event_id|value|screen_x|screen_y|uia_observation_id)"') 'NoUia JSON sin campos UIA ni coordenadas absolutas'
        Assert-That (-not $session.Markdown.Contains('UI Automation')) 'NoUia Markdown sin UI Automation'
        foreach ($wrapper in @($session.Doc.events)) {
            $propNames = @($wrapper.PSObject.Properties.Name)
            Assert-That ($propNames.Count -eq 2 -and $propNames -contains 'at_ms' -and $propNames -contains 'event') 'NoUia evento solo at_ms y event'
        }
        $clicks = @($session.Doc.events | Where-Object { $_.event.type -eq 'click' })
        Assert-That ($clicks.Count -eq 2) 'NoUia dos clics v0.2'
        Assert-That (-not (Has-JsonProp $clicks[0].event 'uia_observation_id')) 'NoUia clic 1 sin uia_observation_id'
        Assert-Approx ([int]$clicks[0].event.x) ([int]$c1.RelX) 4 'NoUia clic 1 x relativa'
        Assert-Approx ([int]$clicks[0].event.y) ([int]$c1.RelY) 4 'NoUia clic 1 y relativa'
        Assert-That ($clicks[0].event.after_capture.status -eq 'linked') 'NoUia clic 1 captura vinculada'
        Assert-That ($clicks[1].event.button -eq 'right') 'NoUia clic 2 derecho'
        Assert-Approx ([int]$clicks[1].event.x) ([int]$c2.RelX) 4 'NoUia clic 2 x relativa'

        $newSessionButton = Wait-CardButtonEnabled $trace.Root 'Nueva sesión' 6000 'NoUia nueva sesión'
        Invoke-ButtonPattern $newSessionButton
        Wait-CardText $trace.Root 'Disponible' 6000 'NoUia vuelta a reposo' | Out-Null
        $resetOff = Wait-Until {
            $resetCard = Get-InteractionCard $trace.Root
            if (-not $resetCard) { return $false }
            $resetCheckbox = Get-UiaCheckbox $resetCard
            if (-not $resetCheckbox) { return $false }
            return ((Get-CheckboxState $resetCheckbox) -eq 'Off')
        } 5000 'NoUia casilla UIA Off tras nueva sesión'
        Assert-That ($resetOff -eq $true) 'NoUia casilla UIA sigue Off tras nueva sesión'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
    }
}

function Invoke-IsolationScenario {
    Write-Section 'Isolation (ventana ajena y superpuesta propias fuera del objetivo)'
    $target = $null
    $other = $null
    $overlay = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-isolation'
    try {
        $target = Start-SyntheticWindow 'target' 60 80 620 460 'I'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $true 'Isolation' | Out-Null

        $c1 = Invoke-SyntheticControlClick $target 'btnGuardar' 'Guardar cambios' 'Button' 'left' 'Isolation clic objetivo previo'
        Wait-CardStats $trace.Root -Clicks 1 -Screenshots 2 -UiaCaptured 1 -UiaDegraded 0 -Label 'Isolation clic objetivo previo' | Out-Null

        $targetRect = Get-VisibleRectOrFail $target.Hwnd 'Isolation objetivo'
        $overlay = Start-SyntheticWindow 'overlay' ([int]$targetRect.Left) ([int]$targetRect.Top) ([int]$targetRect.Width) ([int]$targetRect.Height) 'I'
        Start-Sleep -Milliseconds 250
        Invoke-OverlayClick $overlay 260 130 'Isolation clic superpuesta' | Out-Null
        Start-Sleep -Milliseconds 900
        $afterOverlay = Wait-CardStats $trace.Root -Clicks 1 -UiaCaptured 1 -UiaDegraded 0 -Label 'Isolation tras superpuesta'
        Assert-That ($afterOverlay.Screenshots -eq 2) 'Isolation clic en superpuesta no añade capturas'
        Stop-OwnProcess $overlay.Process
        $overlay = $null

        $other = Start-SyntheticWindow 'other' 760 120 420 300 'J'
        Start-Sleep -Milliseconds 250
        Invoke-SyntheticControlClick $other 'btnAjeno' 'Boton ajeno' 'Button' 'left' 'Isolation clic ventana ajena' | Out-Null
        Start-Sleep -Milliseconds 900
        $afterOther = Wait-CardStats $trace.Root -Clicks 1 -UiaCaptured 1 -UiaDegraded 0 -Label 'Isolation tras ajena'
        Assert-That ($afterOther.Screenshots -eq 2) 'Isolation clic en ventana ajena no añade capturas'

        $c2 = Invoke-SyntheticControlClick $target 'btnCancelar' 'Cancelar operacion' 'Button' 'right' 'Isolation clic objetivo posterior'
        Wait-CardStats $trace.Root -Clicks 2 -Screenshots 3 -UiaCaptured 2 -UiaDegraded 0 -Label 'Isolation clic objetivo posterior' | Out-Null

        Stop-UiaTestSession $trace.Root 'Isolation'
        Assert-That (@(Get-BundleDirs $destination).Count -eq 0) 'Isolation detener no escribe bundles antes de exportar'
        $bundle = Export-UiaTestBundle $trace.Root $destination 'Isolation'
        Invoke-BundleValidator $bundle.FullName '0.3' 'Isolation'
        Assert-NoDummyLeak $bundle.FullName 'Isolation'

        $session = Read-SessionBundle $bundle.FullName
        Assert-That ($session.Raw -notmatch 'btnAjeno|Boton ajeno|AJENA|SUPERPUESTO') 'Isolation evidencia sin controles ni títulos de ventanas ajenas'
        Assert-That ($session.Raw -notmatch '"(?:value|screen_x|screen_y|absolute_x|absolute_y)"') 'Isolation JSON sin value ni coordenadas absolutas'
        Assert-That ($session.Doc.application.name -eq $script:TargetExeName) 'Isolation evidencia asociada al ejecutable objetivo'
        $graph = Assert-V03EventGraph $session.Doc 2 'Isolation'
        foreach ($obs in $graph.Observations) {
            Assert-That ($obs.event.status -eq 'captured') "Isolation observación $($obs.event_id) capturada"
            $control = $obs.event.control
            Assert-That (@('btnGuardar', 'btnCancelar') -contains $control.automation_id) "Isolation control $($obs.event_id) es del objetivo"
        }
        $click1 = $graph.Clicks[0]
        $obs1 = Get-ObservationForClick $graph $click1
        Assert-Approx ([int]$click1.event.x) ([int]$c1.RelX) 4 'Isolation clic 1 x relativa'
        Assert-Approx ([int]$click1.event.y) ([int]$c1.RelY) 4 'Isolation clic 1 y relativa'
        Assert-That ($obs1.event.control.automation_id -eq 'btnGuardar') 'Isolation clic 1 captura btnGuardar'
        $click2 = $graph.Clicks[1]
        $obs2 = Get-ObservationForClick $graph $click2
        Assert-Approx ([int]$click2.event.x) ([int]$c2.RelX) 4 'Isolation clic 2 x relativa'
        Assert-That ($obs2.event.control.automation_id -eq 'btnCancelar') 'Isolation clic 2 captura btnCancelar'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
        if ($other) { Stop-OwnProcess $other.Process }
        if ($overlay) { Stop-OwnProcess $overlay.Process }
    }
}

function Invoke-DegradedScenario {
    Write-Section 'Degraded (bloqueo del objetivo -> degradada y recuperación)'
    $target = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-degraded'
    try {
        $target = Start-SyntheticWindow 'target' 80 80 620 460 'D'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $true 'Degraded' | Out-Null

        Invoke-SyntheticControlClick $target 'btnLento' 'Accion lenta' 'Button' 'left' 'Degraded clic lento' | Out-Null
        $stats1 = Wait-CardStats $trace.Root -Clicks 1 -UiaCaptured 0 -UiaDegraded 1 -TimeoutMs 12000 -Label 'Degraded clic lento'
        $noticeText = Wait-CardText $trace.Root 'Alguna observación UIA se degradó explícitamente' 8000 'Degraded aviso'
        Assert-That ($null -ne $noticeText) 'Degraded aviso visible de observación degradada'
        Start-Sleep -Milliseconds 1900

        $c2 = Invoke-SyntheticControlClick $target 'btnGuardar' 'Guardar cambios' 'Button' 'left' 'Degraded clic recuperacion'
        Wait-CardStats $trace.Root -Clicks 2 -UiaCaptured 1 -UiaDegraded 1 -Label 'Degraded recuperacion' | Out-Null

        Stop-UiaTestSession $trace.Root 'Degraded'
        Assert-That (@(Get-BundleDirs $destination).Count -eq 0) 'Degraded detener no escribe bundles antes de exportar'
        $bundle = Export-UiaTestBundle $trace.Root $destination 'Degraded'
        $exportedText = Wait-CardText $trace.Root 'UIA 1/2' 6000 'Degraded resumen exportado'
        Assert-That ($null -ne $exportedText) 'Degraded resumen exportado muestra UIA 1/2'
        Assert-That ($exportedText.Contains('1 degradadas')) 'Degraded resumen exportado indica 1 degradada'
        Invoke-BundleValidator $bundle.FullName '0.3' 'Degraded'
        Assert-NoDummyLeak $bundle.FullName 'Degraded'

        $session = Read-SessionBundle $bundle.FullName
        $graph = Assert-V03EventGraph $session.Doc 2 'Degraded'
        $obs1 = Get-ObservationForClick $graph $graph.Clicks[0]
        $obs2 = Get-ObservationForClick $graph $graph.Clicks[1]
        $degradedStatus = [string]$obs1.event.status
        Write-Host "[INFO] Degraded: estado observado en clic lento = $degradedStatus"
        Assert-That (@('timeout', 'provider_error', 'target_changed') -contains $degradedStatus) 'Degraded primer clic con estado degradado explícito' $degradedStatus
        Assert-That (-not (Has-JsonProp $obs1.event 'control')) 'Degraded observación degradada sin control'
        Assert-That ([string]$obs2.event.status -eq 'captured') 'Degraded clic posterior recuperado y capturado'
        Assert-That ($obs2.event.control.automation_id -eq 'btnGuardar') 'Degraded recuperación captura btnGuardar'
        Assert-Approx ([int]$graph.Clicks[1].event.x) ([int]$c2.RelX) 4 'Degraded recuperación x relativa'
        Assert-That ($session.Markdown.Contains('**Estado UIA:** no disponible (`' + $degradedStatus + '`)')) 'Degraded Markdown muestra estado degradado'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
    }
}

function Invoke-DegradedStopScenario {
    Write-Section 'DegradedStop (detención con consulta UIA pendiente -> stopped)'
    $target = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-degraded-stop'
    try {
        $target = Start-SyntheticWindow 'target' 80 80 620 460 'S'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $true 'DegradedStop' | Out-Null

        # Resolver el botón y su patrón antes del clic lento para que la orden
        # de detención llegue al motor dentro de la ventana inmediata de 300 ms.
        $card = Get-InteractionCard $trace.Root
        $stopButton = Find-CardButton $card 'Detener'
        Require-That ($null -ne $stopButton -and $stopButton.Current.IsEnabled) 'DegradedStop boton Detener disponible de inmediato'
        $stopPattern = $stopButton.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
        Invoke-SyntheticControlClick $target 'btnLento' 'Accion lenta' 'Button' 'left' 'DegradedStop clic lento' | Out-Null
        $stopPattern.Invoke()
        $stoppedText = Wait-CardText $trace.Root 'Sesión detenida' 10000 'DegradedStop'
        Assert-That ($null -ne $stoppedText) 'DegradedStop sesión detenida antes de completar UIA'
        Wait-CardStats $trace.Root -Clicks 1 -UiaCaptured 0 -UiaDegraded 1 -Label 'DegradedStop' | Out-Null
        $noticeText = Wait-CardText $trace.Root 'Alguna observación UIA se degradó explícitamente' 6000 'DegradedStop aviso'
        Assert-That ($null -ne $noticeText) 'DegradedStop aviso visible de degradación'
        Assert-That (@(Get-BundleDirs $destination).Count -eq 0) 'DegradedStop detener no escribe bundles antes de exportar'

        $bundle = Export-UiaTestBundle $trace.Root $destination 'DegradedStop'
        $exportedText = Wait-CardText $trace.Root 'UIA 0/1' 6000 'DegradedStop resumen exportado'
        Assert-That ($null -ne $exportedText) 'DegradedStop resumen exportado muestra UIA 0/1'
        Assert-That ($exportedText.Contains('1 degradadas')) 'DegradedStop resumen exportado indica 1 degradada'
        Invoke-BundleValidator $bundle.FullName '0.3' 'DegradedStop'
        Assert-NoDummyLeak $bundle.FullName 'DegradedStop'

        $session = Read-SessionBundle $bundle.FullName
        $graph = Assert-V03EventGraph $session.Doc 1 'DegradedStop'
        $obs = Get-ObservationForClick $graph $graph.Clicks[0]
        Assert-That ([string]$obs.event.status -eq 'stopped') 'DegradedStop observación pendiente marcada stopped'
        Assert-That (-not (Has-JsonProp $obs.event 'control')) 'DegradedStop observación stopped sin control'
        Assert-That ($session.Markdown.Contains('**Estado UIA:** no disponible (`stopped`)')) 'DegradedStop Markdown muestra stopped'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
    }
}

function Invoke-DegradedGeometryScenario {
    Write-Section 'DegradedGeometry (objetivo desplazado tras el clic -> target_changed)'
    $target = $null
    $trace = $null
    $destination = Join-Path $script:WorkRoot 'dest-degraded-geometry'
    try {
        $target = Start-SyntheticWindow 'target' 100 80 620 460 'G'
        $trace = Start-TraceApp
        Start-UiaTestSession $trace $target $destination $true 'DegradedGeometry' | Out-Null

        Invoke-SyntheticControlClick $target 'btnDesplazar' 'Desplazar objetivo' 'Button' 'left' 'DegradedGeometry clic desplazar' | Out-Null
        Wait-CardStats $trace.Root -Clicks 1 -UiaCaptured 0 -UiaDegraded 1 -TimeoutMs 10000 -Label 'DegradedGeometry' | Out-Null
        $noticeText = Wait-CardText $trace.Root 'Alguna observación UIA se degradó explícitamente' 6000 'DegradedGeometry aviso'
        Assert-That ($null -ne $noticeText) 'DegradedGeometry aviso visible de degradación'
        Start-Sleep -Milliseconds 500

        Stop-UiaTestSession $trace.Root 'DegradedGeometry'
        Assert-That (@(Get-BundleDirs $destination).Count -eq 0) 'DegradedGeometry detener no escribe bundles antes de exportar'
        $bundle = Export-UiaTestBundle $trace.Root $destination 'DegradedGeometry'
        Invoke-BundleValidator $bundle.FullName '0.3' 'DegradedGeometry'
        Assert-NoDummyLeak $bundle.FullName 'DegradedGeometry'

        $session = Read-SessionBundle $bundle.FullName
        $graph = Assert-V03EventGraph $session.Doc 1 'DegradedGeometry'
        $obs = Get-ObservationForClick $graph $graph.Clicks[0]
        Assert-That ([string]$obs.event.status -eq 'target_changed') 'DegradedGeometry observación marcada target_changed'
        Assert-That (-not (Has-JsonProp $obs.event 'control')) 'DegradedGeometry observación sin control'
        Assert-That ([string]$graph.Clicks[0].event.after_capture.status -ne 'linked') 'DegradedGeometry captura posterior no vinculada tras desplazamiento'
    } finally {
        if ($trace) { Stop-OwnProcess $trace.Process }
        if ($target) { Stop-OwnProcess $target.Process }
    }
}

$scenarios = @()
if ($Scenario -eq 'All') {
    $scenarios = @('OptIn', 'NoUia', 'Isolation', 'Degraded', 'DegradedStop', 'DegradedGeometry')
} else {
    $scenarios = @($Scenario)
}

try {
    foreach ($name in $scenarios) {
        try {
            switch ($name) {
                'OptIn' { Invoke-OptInScenario }
                'NoUia' { Invoke-NoUiaScenario }
                'Isolation' { Invoke-IsolationScenario }
                'Degraded' { Invoke-DegradedScenario }
                'DegradedStop' { Invoke-DegradedStopScenario }
                'DegradedGeometry' { Invoke-DegradedGeometryScenario }
            }
        } catch {
            Add-Fail "$name abortado" $_.Exception.Message
        }
    }
} finally {
    foreach ($process in $script:CreatedProcesses) {
        Stop-OwnProcess $process
    }
    if (-not $KeepArtifacts) {
        if (Test-Path -LiteralPath $script:WorkRoot) {
            try { Remove-Item -LiteralPath $script:WorkRoot -Recurse -Force -ErrorAction Stop } catch {
                Write-Host "[INFO] No se pudo limpiar por completo el directorio temporal: $($script:WorkRoot)"
            }
        }
    } else {
        Write-Host "[INFO] Artefactos conservados en: $($script:WorkRoot)"
    }
}

Write-Host ''
Write-Host ("[RESULT] TRACE-007 UIA: {0} comprobaciones superadas, {1} fallidas" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) {
    foreach ($failure in $script:Failures) { Write-Host ("  fallo: " + $failure) }
    exit 1
}
exit 0
