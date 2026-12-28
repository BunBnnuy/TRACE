<#
.SYNOPSIS
Pruebas funcionales de integracion TRACE-005 sobre la app empaquetada y el
backend nativo real de Windows, sin capturas del escritorio ni lectura de
ventanas ajenas.

.DESCRIPTION
Solo usa ventanas sinteticas propias (TraceSyntheticWindow.exe) con patrones
de color distinguibles y datos ficticios. Opera TRACE mediante UI Automation
(UIA) y el dialogo nativo de carpeta del propio proceso de TRACE.

Cobertura:
- captura puntual con una ventana sintetica superpuesta (topmost) sobre la
  ventana objetivo;
- verificacion de pixeles del PNG (paleta objetivo presente, paleta de la
  ventana superpuesta ausente);
- PNG, session.json y session.md vinculados (ruta relativa, dimensiones y
  SHA-256);
- segunda captura y segundo destino sin sobrescritura;
- rechazo al minimizar y al cerrar la ventana objetivo, sin archivos nuevos.

Requisitos: Windows PowerShell 5.1 en STA, .NET Framework 4.x (csc.exe) y el
ejecutable empaquetado src-tauri\target\release\trace.exe.

Ejemplo:
  powershell.exe -NoProfile -STA -ExecutionPolicy Bypass -File tests\capture\run-capture-tests.ps1
#>
[CmdletBinding()]
param(
    [string]$TraceExe = '',
    [string]$WorkRoot = ''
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

public static class CaptureWinNative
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

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumProc proc, IntPtr lparam);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern int GetClassNameW(IntPtr hwnd, StringBuilder sb, int n);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, string lParam);

    [DllImport("user32.dll")]
    public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int cmd);

    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")]
    private static extern IntPtr GetWindowLongPtr64(IntPtr hwnd, int idx);

    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(POINT point);

    public static long GetExStyle(IntPtr hwnd)
    {
        return GetWindowLongPtr64(hwnd, -20).ToInt64();
    }

    public static IntPtr PointWindow(int x, int y)
    {
        POINT point;
        point.X = x;
        point.Y = y;
        return WindowFromPoint(point);
    }

    public static IntPtr[] TopLevelForPid(uint wanted)
    {
        List<IntPtr> list = new List<IntPtr>();
        EnumWindows(delegate(IntPtr hwnd, IntPtr lparam)
        {
            uint pid;
            GetWindowThreadProcessId(hwnd, out pid);
            if (pid == wanted)
            {
                list.Add(hwnd);
            }
            return true;
        }, IntPtr.Zero);
        return list.ToArray();
    }

    public static string ClassOf(IntPtr hwnd)
    {
        StringBuilder buffer = new StringBuilder(256);
        GetClassNameW(hwnd, buffer, buffer.Capacity);
        return buffer.ToString();
    }
}
"@

Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public sealed class PngPaletteStats
{
    public int Width;
    public int Height;
    public int PixelCount;
    public int[] Counts;
}

public static class TracePngInspector
{
    public static PngPaletteStats Analyze(string path, int[] rgbColors)
    {
        PngPaletteStats stats = new PngPaletteStats();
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

$script:Passed = 0
$script:Failed = 0

function Write-Section {
    param([string]$Title)
    Write-Host ''
    Write-Host "== $Title =="
}

function Assert-That {
    param(
        [bool]$Condition,
        [string]$Name,
        [string]$Detail = ''
    )
    if ($Condition) {
        $script:Passed++
        Write-Host "[PASS] $Name"
        return
    }
    $script:Failed++
    $message = if ([string]::IsNullOrEmpty($Detail)) { $Name } else { "$Name :: $Detail" }
    Write-Host "[FAIL] $message"
    throw $message
}

function Wait-Until {
    param(
        [scriptblock]$Condition,
        [int]$TimeoutMs = 15000,
        [string]$Description = 'condicion'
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
        Start-Sleep -Milliseconds 150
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
    param(
        $Root,
        [string]$Name,
        $ControlType
    )
    $nameCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::NameProperty) $Name
    $typeCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ControlTypeProperty) $ControlType
    $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@($nameCondition, $typeCondition))
    return $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Find-ByName {
    param(
        $Root,
        [string]$Name
    )
    $condition = New-UIACondition ([System.Windows.Automation.AutomationElement]::NameProperty) $Name
    return $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}

function Get-CaptureCard {
    param($TraceRoot)
    return Find-ByTypeAndName $TraceRoot 'Captura puntual' ([System.Windows.Automation.ControlType]::Group)
}

function Get-CardElementsLike {
    param(
        $Card,
        [string]$Needle
    )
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
    param(
        $Card,
        [string]$Text
    )
    $all = $Card.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    for ($i = 0; $i -lt $all.Count; $i++) {
        $element = $all.Item($i)
        if ($element.Current.Name -eq $Text) {
            return $element
        }
    }
    return $null
}

function Invoke-ButtonPattern {
    param($Button)
    $pattern = $Button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $pattern.Invoke()
}

function Get-BundleDirs {
    param([string]$Destination)
    return @(Get-ChildItem -LiteralPath $Destination -Directory -Filter 'TRACE-*' -ErrorAction SilentlyContinue | Sort-Object Name)
}

function Get-BundleFileHashes {
    param([string]$BundleDirectory)
    $map = @{}
    foreach ($relative in @('session.json', 'session.md', 'screenshots\01-captura.png')) {
        $full = Join-Path $BundleDirectory $relative
        $map[$relative] = (Get-FileHash -LiteralPath $full -Algorithm SHA256).Hash.ToLowerInvariant()
    }
    return $map
}

function Assert-HashesEqual {
    param(
        [hashtable]$Before,
        [hashtable]$After,
        [string]$Prefix
    )
    foreach ($key in $Before.Keys) {
        Assert-That ($After[$key] -eq $Before[$key]) "$Prefix sin cambios: $key"
    }
}

function Open-FolderDialogAndPick {
    param(
        $TraceRoot,
        [int]$TracePid,
        [string]$Destination,
        [string]$ChooseButtonName
    )
    $card = Wait-Until { Get-CaptureCard $TraceRoot } 8000 'panel Captura puntual'
    $choose = Wait-Until {
        $current = Get-CaptureCard $TraceRoot
        if (-not $current) { return $null }
        $button = Find-ByTypeAndName $current $ChooseButtonName ([System.Windows.Automation.ControlType]::Button)
        if ($button -and $button.Current.IsEnabled) { return $button }
        return $null
    } 8000 "boton $ChooseButtonName"
    Invoke-ButtonPattern $choose

    $dialog = Wait-Until {
        $ownWindows = @([CaptureWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [CaptureWinNative]::ClassOf($_) -eq '#32770' })
        if ($ownWindows.Count -gt 0) { return $ownWindows[0] }
        return $null
    } 15000 'dialogo nativo de carpeta de TRACE'
    Start-Sleep -Milliseconds 800

    $dialogRoot = [System.Windows.Automation.AutomationElement]::FromHandle($dialog)
    $edit = Wait-Until {
        $idCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::AutomationIdProperty) '1152'
        $classCondition = New-UIACondition ([System.Windows.Automation.AutomationElement]::ClassNameProperty) 'Edit'
        $condition = [System.Windows.Automation.AndCondition]::new([System.Windows.Automation.Condition[]]@($idCondition, $classCondition))
        return $dialogRoot.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
    } 10000 'campo Carpeta del selector nativo'
    $useButton = Wait-Until {
        return Find-ByName $dialogRoot 'Usar esta carpeta'
    } 10000 'boton Usar esta carpeta'

    $editHwnd = [IntPtr]$edit.Current.NativeWindowHandle
    $useHwnd = [IntPtr]$useButton.Current.NativeWindowHandle
    Assert-That ($editHwnd -ne [IntPtr]::Zero) 'Selector nativo: campo Carpeta tiene ventana nativa'
    Assert-That ($useHwnd -ne [IntPtr]::Zero) 'Selector nativo: boton Usar esta carpeta tiene ventana nativa'

    # WM_SETTEXT y BM_CLICK se envian solo a los controles del dialogo nativo
    # abierto por el propio proceso de TRACE.
    [CaptureWinNative]::SendMessage($editHwnd, 0x000C, [IntPtr]::Zero, $Destination) | Out-Null
    Start-Sleep -Milliseconds 250
    [CaptureWinNative]::SendMessage($useHwnd, 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null

    Wait-Until {
        $remaining = @([CaptureWinNative]::TopLevelForPid([uint32]$TracePid) | Where-Object { [CaptureWinNative]::ClassOf($_) -eq '#32770' })
        return ($remaining.Count -eq 0)
    } 10000 'cierre del dialogo de carpeta' | Out-Null
    Start-Sleep -Milliseconds 400

    $shown = Wait-Until {
        $current = Get-CaptureCard $TraceRoot
        if (-not $current) { return $null }
        return Find-CardElementExact $current $Destination
    } 8000 'ruta de destino visible en TRACE'
    Assert-That ($null -ne $shown) 'Destino elegido visible en TRACE' $Destination
}

function Invoke-CaptureAndWait {
    param(
        $TraceRoot,
        [string]$Destination,
        [string]$Label
    )
    $existingNames = @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
    $captureButton = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        $button = Find-ByTypeAndName $card 'Capturar y exportar' ([System.Windows.Automation.ControlType]::Button)
        if ($button -and $button.Current.IsEnabled) { return $button }
        return $null
    } 8000 "$Label boton Capturar y exportar habilitado"
    Invoke-ButtonPattern $captureButton

    $bundle = Wait-Until {
        $hits = @(Get-BundleDirs $Destination | Where-Object {
            $existingNames -notcontains $_.Name -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'session.json') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'session.md') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'screenshots\01-captura.png') -PathType Leaf)
        })
        if ($hits.Count -ge 1) { return $hits[0] }
        return $null
    } 20000 "$Label bundle con los tres archivos"

    $shownPath = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        return Find-CardElementExact $card $bundle.FullName
    } 10000 "$Label ruta del bundle en la interfaz"
    $success = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        $hits = @(Get-CardElementsLike $card 'Evidencia guardada')
        if ($hits.Count -gt 0) { return $hits[0] }
        return $null
    } 10000 "$Label confirmacion Evidencia guardada"
    Start-Sleep -Milliseconds 150

    $newDirs = @(Get-BundleDirs $Destination | Where-Object { $existingNames -notcontains $_.Name })
    Assert-That ($newDirs.Count -eq 1) "$Label crea exactamente un bundle nuevo" "nuevos=$($newDirs.Count)"
    Assert-That ($null -ne $shownPath) "$Label muestra la ruta del bundle" $bundle.FullName
    Assert-That ($null -ne $success) "$Label muestra Evidencia guardada"
    return $bundle
}

function Invoke-CaptureExpectingError {
    param(
        $TraceRoot,
        [string]$Destination,
        [string]$ExpectedError,
        [string]$Label
    )
    $before = @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
    $captureButton = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        $button = Find-ByTypeAndName $card 'Capturar y exportar' ([System.Windows.Automation.ControlType]::Button)
        if ($button -and $button.Current.IsEnabled) { return $button }
        return $null
    } 8000 "$Label boton habilitado"
    Invoke-ButtonPattern $captureButton

    $errorElement = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        return Find-CardElementExact $card $ExpectedError
    } 12000 "$Label mensaje de error esperado"
    Assert-That ($null -ne $errorElement) "$Label muestra el rechazo esperado" $ExpectedError

    $reEnabled = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        $errorStillThere = Find-CardElementExact $card $ExpectedError
        $button = Find-ByTypeAndName $card 'Capturar y exportar' ([System.Windows.Automation.ControlType]::Button)
        if ($errorStillThere -and $button -and $button.Current.IsEnabled) { return $button }
        return $null
    } 8000 "$Label boton habilitado tras el error"
    Assert-That ($null -ne $reEnabled) "$Label vuelve a estado estable tras el error"

    $successHits = Wait-Until {
        $card = Get-CaptureCard $TraceRoot
        if (-not $card) { return $null }
        $hits = @(Get-CardElementsLike $card 'Evidencia guardada')
        if ($hits.Count -eq 0) { return $true }
        return $null
    } 3000 "$Label sin confirmacion de exito"
    Assert-That ($successHits -eq $true) "$Label no muestra Evidencia guardada"

    Start-Sleep -Milliseconds 300
    $after = @(Get-BundleDirs $Destination | ForEach-Object { $_.Name })
    $newNames = @($after | Where-Object { $before -notcontains $_ })
    Assert-That ($newNames.Count -eq 0) "$Label no crea archivos ni carpetas nuevas" "nuevas=$($newNames -join ',')"
    Assert-That ($after.Count -eq $before.Count) "$Label conserva los bundles existentes" "antes=$($before.Count) despues=$($after.Count)"
}

function Assert-Bundle {
    param(
        [System.IO.DirectoryInfo]$Bundle,
        [string]$Label,
        [string]$TargetTitle
    )
    $jsonPath = Join-Path $Bundle.FullName 'session.json'
    $mdPath = Join-Path $Bundle.FullName 'session.md'
    $pngPath = Join-Path $Bundle.FullName 'screenshots\01-captura.png'

    Assert-That (Test-Path -LiteralPath $jsonPath -PathType Leaf) "$Label existe session.json"
    Assert-That (Test-Path -LiteralPath $mdPath -PathType Leaf) "$Label existe session.md"
    Assert-That (Test-Path -LiteralPath $pngPath -PathType Leaf) "$Label existe screenshots/01-captura.png"
    $topLevel = @(Get-ChildItem -LiteralPath $Bundle.FullName -Force)
    Assert-That ($topLevel.Count -eq 3) "$Label estructura exacta del bundle" "entradas=$($topLevel.Count)"
    $shotFiles = @(Get-ChildItem -LiteralPath (Join-Path $Bundle.FullName 'screenshots') -File -Force)
    Assert-That ($shotFiles.Count -eq 1 -and $shotFiles[0].Name -eq '01-captura.png') "$Label un unico PNG en screenshots"
    Assert-That ($Bundle.Name -match '^TRACE-\d{8}-\d{6}(-\d+)?$') "$Label nombre de carpeta TRACE valido" $Bundle.Name

    $pngBytes = [IO.File]::ReadAllBytes($pngPath)
    $pngSignature = $pngBytes.Length -ge 8 -and
        $pngBytes[0] -eq 0x89 -and $pngBytes[1] -eq 0x50 -and $pngBytes[2] -eq 0x4E -and $pngBytes[3] -eq 0x47 -and
        $pngBytes[4] -eq 0x0D -and $pngBytes[5] -eq 0x0A -and $pngBytes[6] -eq 0x1A -and $pngBytes[7] -eq 0x0A
    Assert-That $pngSignature "$Label PNG con firma valida"
    $pngHash = (Get-FileHash -LiteralPath $pngPath -Algorithm SHA256).Hash.ToLowerInvariant()

    # Paleta: objetivo #FF00AA / #00AAFF; superpuesto #00FF00 / #FFFF00 / #800000.
    $colors = [int[]]@(0xFF00AA, 0x00AAFF, 0x00FF00, 0xFFFF00, 0x800000)
    $stats = [TracePngInspector]::Analyze($pngPath, $colors)
    $targetPixels = $stats.Counts[0] + $stats.Counts[1]
    Assert-That ($stats.Width -gt 0 -and $stats.Height -gt 0) "$Label PNG decodificable con dimensiones positivas"
    Assert-That ($stats.Counts[0] -gt 10000) "$Label pixeles objetivo magenta (#FF00AA) presentes" "conteo=$($stats.Counts[0])"
    Assert-That ($stats.Counts[1] -gt 10000) "$Label pixeles objetivo cian (#00AAFF) presentes" "conteo=$($stats.Counts[1])"
    Assert-That ($targetPixels -gt ($stats.PixelCount / 2)) "$Label mayoria de pixeles del patron objetivo" "objetivo=$targetPixels total=$($stats.PixelCount)"
    Assert-That ($stats.Counts[2] -eq 0) "$Label ausencia de pixeles superpuestos lima (#00FF00)" "conteo=$($stats.Counts[2])"
    Assert-That ($stats.Counts[3] -eq 0) "$Label ausencia de pixeles superpuestos amarillo (#FFFF00)" "conteo=$($stats.Counts[3])"
    Assert-That ($stats.Counts[4] -eq 0) "$Label ausencia de marca superpuesta rojo oscuro (#800000)" "conteo=$($stats.Counts[4])"

    $jsonText = [IO.File]::ReadAllText($jsonPath, [Text.Encoding]::UTF8)
    $json = $jsonText | ConvertFrom-Json
    Assert-That ($json.contract_version -eq '0.1') "$Label JSON contract_version 0.1"
    Assert-That ($json.session_id -eq $Bundle.Name) "$Label JSON session_id coincide con la carpeta" "$($json.session_id) vs $($Bundle.Name)"
    Assert-That ($json.title -like "Captura puntual*$TargetTitle*") "$Label JSON titulo incluye el objetivo ficticio"
    Assert-That ($json.captured_at -match '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$') "$Label JSON captured_at UTC RFC3339 con milisegundos" $json.captured_at
    Assert-That ($json.application.name -eq 'TraceSyntheticWindow.exe') "$Label JSON aplicacion objetivo" $json.application.name
    Assert-That ($json.application.executable -eq 'TraceSyntheticWindow.exe') "$Label JSON ejecutable objetivo" $json.application.executable
    Assert-That ([string]::IsNullOrWhiteSpace($json.environment.os_version) -eq $false) "$Label JSON entorno Windows informado"
    Assert-That ($json.environment.os_version -eq $script:ExpectedOsVersion) "$Label JSON os_version coincide con fuente independiente" "$($json.environment.os_version) vs $($script:ExpectedOsVersion)"
    Assert-That ($json.environment.os_build -eq $script:ExpectedOsBuild) "$Label JSON os_build coincide con fuente independiente" "$($json.environment.os_build) vs $($script:ExpectedOsBuild)"

    Assert-That (@($json.screenshots).Count -eq 1) "$Label JSON una captura en catalogo"
    $shot = $json.screenshots[0]
    Assert-That ($shot.id -eq 'captura-01') "$Label JSON id de captura" $shot.id
    Assert-That ($shot.path -eq 'screenshots/01-captura.png') "$Label JSON ruta relativa PNG" $shot.path
    Assert-That ($shot.caption -eq 'Captura puntual de la ventana seleccionada') "$Label JSON caption de captura"
    Assert-That ($shot.width -eq $stats.Width -and $shot.height -eq $stats.Height) "$Label JSON dimensiones coinciden con PNG" "json=$($shot.width)x$($shot.height) png=$($stats.Width)x$($stats.Height)"
    Assert-That ($shot.sha256 -match '^[0-9a-f]{64}$') "$Label JSON sha256 hexadecimal de 64"
    Assert-That ($shot.sha256 -eq $pngHash) "$Label JSON sha256 coincide con los bytes del PNG" "$($shot.sha256) vs $pngHash"

    $relativePng = [IO.Path]::GetFullPath((Join-Path $Bundle.FullName ($shot.path -replace '/', '\')))
    Assert-That ($relativePng -ieq [IO.Path]::GetFullPath($pngPath)) "$Label referencia JSON resuelve al PNG del bundle"
    Assert-That (Test-Path -LiteralPath $relativePng -PathType Leaf) "$Label referencia JSON apunta a archivo existente"

    Assert-That (@($json.events).Count -eq 1) "$Label JSON un evento"
    $event = $json.events[0]
    Assert-That ($event.at_ms -eq 0) "$Label JSON evento at_ms 0"
    Assert-That ($event.event.type -eq 'screenshot') "$Label JSON evento tipo screenshot"
    Assert-That ($event.event.screenshot_id -eq $shot.id) "$Label JSON evento referencia la captura" $event.event.screenshot_id

    $markdown = [IO.File]::ReadAllText($mdPath, [Text.Encoding]::UTF8)
    Assert-That ($markdown.Contains($Bundle.Name)) "$Label Markdown incluye session_id"
    Assert-That ($markdown.Contains('## Referencias PNG')) "$Label Markdown seccion Referencias PNG"
    Assert-That ($markdown.Contains('captura-01')) "$Label Markdown referencia captura-01"
    Assert-That ($markdown.Contains($shot.path)) "$Label Markdown incluye la ruta relativa PNG"
    Assert-That ($markdown.Contains($pngHash)) "$Label Markdown incluye SHA-256 del PNG"
    Assert-That ($markdown.Contains('![Captura puntual de la ventana seleccionada](screenshots/01-captura.png)')) "$Label Markdown enlace de imagen al PNG"
    $links = @([regex]::Matches($markdown, '!\[[^\]]*\]\(([^)]+)\)'))
    Assert-That ($links.Count -eq 1) "$Label Markdown un enlace de imagen" "enlaces=$($links.Count)"
    Assert-That ($links[0].Groups[1].Value -eq $shot.path) "$Label Markdown enlace coincide con ruta JSON" $links[0].Groups[1].Value
    $markdownPng = [IO.Path]::GetFullPath((Join-Path $Bundle.FullName ($links[0].Groups[1].Value -replace '/', '\')))
    Assert-That ($markdownPng -ieq [IO.Path]::GetFullPath($pngPath)) "$Label enlace Markdown resuelve al PNG del bundle"
    Assert-That ($markdown.Contains('TRACE\-SINTETICO\-OBJETIVO\-005 Cliente Ficticio')) "$Label Markdown incluye titulo ficticio escapado"

    $hashes = Get-BundleFileHashes $Bundle.FullName
    return [pscustomobject]@{
        Bundle = $Bundle
        Name = $Bundle.Name
        JsonPath = $jsonPath
        MarkdownPath = $mdPath
        PngPath = $pngPath
        Sha256 = $pngHash
        Width = $stats.Width
        Height = $stats.Height
        TargetMagenta = $stats.Counts[0]
        TargetCyan = $stats.Counts[1]
        OverlayLime = $stats.Counts[2]
        OverlayYellow = $stats.Counts[3]
        OverlayDarkRed = $stats.Counts[4]
        FileHashes = $hashes
    }
}

$runId = (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + ([Guid]::NewGuid().ToString('N').Substring(0, 6))
$baseWork = if ([string]::IsNullOrWhiteSpace($WorkRoot)) { Join-Path $env:TEMP 'TRACE-005-capture-tests' } else { $WorkRoot }
$runDir = Join-Path $baseWork $runId
$dest1 = Join-Path $runDir 'destino-1'
$dest2 = Join-Path $runDir 'destino-2'
New-Item -ItemType Directory -Force -Path $dest1 | Out-Null
New-Item -ItemType Directory -Force -Path $dest2 | Out-Null

$syntheticExe = Join-Path $runDir 'TraceSyntheticWindow.exe'
& $csc /nologo /target:winexe /optimize+ /r:System.Windows.Forms.dll /r:System.Drawing.dll "/out:$syntheticExe" $syntheticSource
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $syntheticExe -PathType Leaf)) {
    throw 'No se pudo compilar la ventana sintetica de prueba.'
}

$targetTitle = 'TRACE-SINTETICO-OBJETIVO-005 Cliente Ficticio'
$overlayTitle = 'TRACE-SINTETICO-SUPERPUESTO-005 Ficticio'
$workingArea = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$targetWidth = 520
$targetHeight = 340
$targetX = [Math]::Max($workingArea.Left, $workingArea.Right - $targetWidth - 24)
$targetY = [Math]::Max($workingArea.Top, $workingArea.Top + 24)

$traceHash = (Get-FileHash -LiteralPath $tracePath -Algorithm SHA256).Hash.ToLowerInvariant()
$independentOs = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
$independentVersion = [version]$independentOs.Version
$script:ExpectedOsVersion = "Windows $($independentVersion.Major).$($independentVersion.Minor)"
$script:ExpectedOsBuild = [string]$independentOs.BuildNumber
if ([string]::IsNullOrWhiteSpace($script:ExpectedOsVersion) -or [string]::IsNullOrWhiteSpace($script:ExpectedOsBuild)) {
    throw 'No se pudo obtener la version real de Windows desde Win32_OperatingSystem.'
}
Write-Host 'TRACE-005 - pruebas funcionales de captura puntual (Windows, UIA, ventanas sinteticas)'
Write-Host "Entorno: $([Environment]::OSVersion.VersionString) | PowerShell $($PSVersionTable.PSVersion) | Apartment $([Threading.Thread]::CurrentThread.GetApartmentState())"
Write-Host "Fuente independiente Win32_OperatingSystem: Caption [$($independentOs.Caption)] | Version [$($independentOs.Version)] | BuildNumber [$($independentOs.BuildNumber)]"
Write-Host "Version esperada en session.json: os_version [$($script:ExpectedOsVersion)] | os_build [$($script:ExpectedOsBuild)]"
Write-Host "Ejecutable empaquetado: $tracePath"
Write-Host "SHA-256 ejecutable: $traceHash"
Write-Host "Directorio de artefactos temporales: $runDir"

$target = $null
$overlay = $null
$trace = $null
$exitCode = 0
$bundle1Info = $null
$bundle2Info = $null
$bundle3Info = $null
$hashesBundle1 = $null
$hashesBundle2 = $null

try {
    Write-Section '1. Ventana sintetica objetivo y arranque de TRACE empaquetado'
    $target = Start-Process -FilePath $syntheticExe -ArgumentList @('target', "$targetX", "$targetY", "$targetWidth", "$targetHeight") -PassThru
    Wait-Until {
        $target.Refresh()
        return ($target.MainWindowHandle -ne [IntPtr]::Zero -and $target.MainWindowTitle -eq $targetTitle)
    } 10000 'ventana sintetica objetivo' | Out-Null
    $targetHwnd = $target.MainWindowHandle
    $targetRect = New-Object 'CaptureWinNative+RECT'
    Assert-That ([CaptureWinNative]::GetWindowRect($targetHwnd, [ref]$targetRect)) 'Ventana objetivo sintetica creada y con rectangulo'
    Write-Host "Objetivo: PID $($target.Id), HWND 0x$('{0:X}' -f $targetHwnd.ToInt64()), titulo [$targetTitle], rect $($targetRect.Left),$($targetRect.Top) $($targetRect.Right - $targetRect.Left)x$($targetRect.Bottom - $targetRect.Top)"

    $trace = Start-Process -FilePath $tracePath -PassThru
    Wait-Until {
        $trace.Refresh()
        return ($trace.MainWindowHandle -ne [IntPtr]::Zero)
    } 20000 'ventana principal de TRACE' | Out-Null
    $traceRoot = [System.Windows.Automation.AutomationElement]::FromHandle($trace.MainWindowHandle)

    $expectedRowName = "$targetTitle TraceSyntheticWindow.exe PID $($target.Id)"
    $targetRow = Wait-Until {
        return Find-ByTypeAndName $traceRoot $expectedRowName ([System.Windows.Automation.ControlType]::Button)
    } 25000 'fila de la ventana sintetica objetivo en TRACE'
    Assert-That ($null -ne $targetRow) 'TRACE enumera la ventana sintetica objetivo' $expectedRowName
    $targetRow.GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    Start-Sleep -Milliseconds 250
    $targetRow.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $selected = Wait-Until {
        $fresh = Find-ByTypeAndName $traceRoot $expectedRowName ([System.Windows.Automation.ControlType]::Button)
        if ($fresh -and $fresh.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -eq [System.Windows.Automation.ToggleState]::On) { return $fresh }
        return $null
    } 8000 'seleccion de la ventana sintetica'
    Assert-That ($null -ne $selected) 'Ventana sintetica objetivo seleccionada en TRACE'

    Write-Section '2. Destino local mediante selector nativo de TRACE'
    Open-FolderDialogAndPick -TraceRoot $traceRoot -TracePid $trace.Id -Destination $dest1 -ChooseButtonName 'Elegir carpeta'
    Write-Host "Destino 1 elegido por el dialogo nativo: $dest1"

    Write-Section '3. Captura puntual con ventana sintetica superpuesta'
    $overlayWidth = $targetRect.Right - $targetRect.Left
    $overlayHeight = $targetRect.Bottom - $targetRect.Top
    $overlay = Start-Process -FilePath $syntheticExe -ArgumentList @('overlay', "$($targetRect.Left)", "$($targetRect.Top)", "$overlayWidth", "$overlayHeight") -PassThru
    Wait-Until {
        $overlay.Refresh()
        return ($overlay.MainWindowHandle -ne [IntPtr]::Zero -and $overlay.MainWindowTitle -eq $overlayTitle)
    } 10000 'ventana sintetica superpuesta' | Out-Null
    $overlayHwnd = $overlay.MainWindowHandle
    [CaptureWinNative]::SetWindowPos($overlayHwnd, [IntPtr](-1), $targetRect.Left, $targetRect.Top, $overlayWidth, $overlayHeight, 0x0040) | Out-Null
    Start-Sleep -Milliseconds 400
    $overlayRect = New-Object 'CaptureWinNative+RECT'
    Assert-That ([CaptureWinNative]::GetWindowRect($overlayHwnd, [ref]$overlayRect)) 'Ventana superpuesta sintetica con rectangulo legible'
    Assert-That ($overlay.Id -ne $target.Id) 'Ventana superpuesta es un proceso propio distinto del objetivo'
    Assert-That ([CaptureWinNative]::IsWindowVisible($overlayHwnd)) 'Ventana superpuesta visible'
    Assert-That (-not [CaptureWinNative]::IsIconic($overlayHwnd)) 'Ventana superpuesta no minimizada'
    $exStyle = [CaptureWinNative]::GetExStyle($overlayHwnd)
    Assert-That (($exStyle -band 0x8) -ne 0) 'Ventana superpuesta marcada topmost (WS_EX_TOPMOST)'
    Assert-That (
        $overlayRect.Left -eq $targetRect.Left -and $overlayRect.Top -eq $targetRect.Top -and
        $overlayRect.Right -eq $targetRect.Right -and $overlayRect.Bottom -eq $targetRect.Bottom
    ) 'Ventana superpuesta cubre exactamente el rectangulo del objetivo'
    $points = @(
        @([int]($targetRect.Left + ($overlayWidth / 2)), [int]($targetRect.Top + ($overlayHeight / 2))),
        @([int]($targetRect.Left + ($overlayWidth / 4)), [int]($targetRect.Top + ($overlayHeight / 4))),
        @([int]($targetRect.Left + (3 * $overlayWidth / 4)), [int]($targetRect.Top + (3 * $overlayHeight / 4)))
    )
    $overlaidAtPoints = $true
    foreach ($point in $points) {
        $hit = [CaptureWinNative]::PointWindow($point[0], $point[1])
        if ($hit -ne $overlayHwnd) {
            $overlaidAtPoints = $false
        }
    }
    Assert-That $overlaidAtPoints 'Ventana sintetica superpuesta esta encima del objetivo en 3 puntos del rectangulo' "PID superpuesto $($overlay.Id)"
    Write-Host "Superpuesta: PID $($overlay.Id), HWND 0x$('{0:X}' -f $overlayHwnd.ToInt64()), titulo [$overlayTitle], topmost=True, mismo rect que el objetivo"

    $bundle1 = Invoke-CaptureAndWait -TraceRoot $traceRoot -Destination $dest1 -Label 'Captura 1 (con superposicion)'
    $bundle1Info = Assert-Bundle -Bundle $bundle1 -Label 'Captura 1' -TargetTitle $targetTitle
    Assert-That ($bundle1Info.OverlayLime -eq 0 -and $bundle1Info.OverlayYellow -eq 0 -and $bundle1Info.OverlayDarkRed -eq 0) 'Captura 1 excluye el patron de la ventana superpuesta'
    Write-Host "Bundle 1: $($bundle1Info.Name) | $($bundle1Info.Width)x$($bundle1Info.Height) | sha256=$($bundle1Info.Sha256)"
    Write-Host "Pixeles: objetivo magenta=$($bundle1Info.TargetMagenta) cian=$($bundle1Info.TargetCyan) | superpuesto lima=$($bundle1Info.OverlayLime) amarillo=$($bundle1Info.OverlayYellow) rojoOscuro=$($bundle1Info.OverlayDarkRed)"
    $hashesBundle1 = $bundle1Info.FileHashes

    if (-not $overlay.HasExited) {
        [void]$overlay.CloseMainWindow()
        Wait-Until { $overlay.Refresh(); return $overlay.HasExited } 5000 'cierre de la ventana superpuesta' | Out-Null
    }
    Assert-That ($overlay.HasExited) 'Ventana superpuesta cerrada tras la captura'

    Write-Section '4. Segunda captura en el mismo destino sin sobrescritura'
    $bundle2 = Invoke-CaptureAndWait -TraceRoot $traceRoot -Destination $dest1 -Label 'Captura 2 (mismo destino)'
    $bundle2Info = Assert-Bundle -Bundle $bundle2 -Label 'Captura 2' -TargetTitle $targetTitle
    Assert-That ($bundle2Info.Name -ne $bundle1Info.Name) 'Segunda captura usa una carpeta distinta' "$($bundle1Info.Name) vs $($bundle2Info.Name)"
    $hashesBundle1After = Get-BundleFileHashes $bundle1.FullName
    Assert-HashesEqual -Before $hashesBundle1 -After $hashesBundle1After -Prefix 'Bundle 1'
    $dest1Bundles = @(Get-BundleDirs $dest1)
    Assert-That ($dest1Bundles.Count -eq 2) 'Destino 1 contiene dos bundles' "conteo=$($dest1Bundles.Count)"
    Assert-That ((Test-Path -LiteralPath (Join-Path $bundle1.FullName 'session.json')) -and (Test-Path -LiteralPath (Join-Path $bundle2.FullName 'session.json'))) 'Ambos bundles del destino 1 se conservan'
    Write-Host "Bundle 2: $($bundle2Info.Name) | $($bundle2Info.Width)x$($bundle2Info.Height) | sha256=$($bundle2Info.Sha256)"
    $hashesBundle2 = $bundle2Info.FileHashes

    Write-Section '5. Segundo destino sin sobrescritura'
    Open-FolderDialogAndPick -TraceRoot $traceRoot -TracePid $trace.Id -Destination $dest2 -ChooseButtonName 'Cambiar carpeta'
    Write-Host "Destino 2 elegido por el dialogo nativo: $dest2"
    $bundle3 = Invoke-CaptureAndWait -TraceRoot $traceRoot -Destination $dest2 -Label 'Captura 3 (segundo destino)'
    $bundle3Info = Assert-Bundle -Bundle $bundle3 -Label 'Captura 3' -TargetTitle $targetTitle
    Assert-That ($bundle3Info.Name -ne $bundle1Info.Name -and $bundle3Info.Name -ne $bundle2Info.Name) 'Tercera captura en otro destino tiene nombre distinto' $bundle3Info.Name

    $dest1AfterThird = @(Get-BundleDirs $dest1)
    $dest2AfterThird = @(Get-BundleDirs $dest2)
    Assert-That ($dest1AfterThird.Count -eq 2) 'Destino 1 conserva exactamente dos bundles tras capturar en destino 2'
    Assert-That ($dest2AfterThird.Count -eq 1 -and $dest2AfterThird[0].Name -eq $bundle3Info.Name) 'Destino 2 contiene exactamente el nuevo bundle'
    Assert-HashesEqual -Before $hashesBundle1 -After (Get-BundleFileHashes $bundle1.FullName) -Prefix 'Bundle 1 tras destino 2'
    Assert-HashesEqual -Before $hashesBundle2 -After (Get-BundleFileHashes $bundle2.FullName) -Prefix 'Bundle 2 tras destino 2'
    Write-Host "Bundle 3: $($bundle3Info.Name) | $($bundle3Info.Width)x$($bundle3Info.Height) | sha256=$($bundle3Info.Sha256)"

    Write-Section '6. Rechazo al minimizar la ventana objetivo'
    $minimizeRequested = [CaptureWinNative]::ShowWindow($targetHwnd, 6)
    Wait-Until { return [CaptureWinNative]::IsIconic($targetHwnd) } 4000 'objetivo minimizado' | Out-Null
    Assert-That ([CaptureWinNative]::IsIconic($targetHwnd)) 'Ventana objetivo minimizada antes de capturar'
    $a = [char]0x00E1
    $o = [char]0x00F3
    $minimizeError = "La ventana seleccionada est${a} minimizada. Rest${a}urala y vuelve a intentarlo."
    Invoke-CaptureExpectingError -TraceRoot $traceRoot -Destination $dest2 -ExpectedError $minimizeError -Label 'Rechazo por minimizar'
    Assert-That ([CaptureWinNative]::IsIconic($targetHwnd)) 'Objetivo sigue minimizado tras el rechazo'
    Write-Host 'Rechazo por minimizar confirmado en la interfaz; sin carpetas nuevas en destino 2.'

    Write-Section '7. Rechazo al cerrar la ventana objetivo'
    [CaptureWinNative]::ShowWindow($targetHwnd, 9) | Out-Null
    Wait-Until { return (-not [CaptureWinNative]::IsIconic($targetHwnd)) } 4000 'objetivo restaurado' | Out-Null
    Assert-That (-not [CaptureWinNative]::IsIconic($targetHwnd)) 'Ventana objetivo restaurada antes de cerrar'
    [void]$target.CloseMainWindow()
    Wait-Until { $target.Refresh(); return $target.HasExited } 6000 'cierre de la ventana objetivo' | Out-Null
    Assert-That ($target.HasExited) 'Ventana objetivo cerrada'
    Assert-That (-not [CaptureWinNative]::IsWindow($targetHwnd)) 'HWND sintetico ya no existe tras cerrar'
    $closeError = "La ventana seleccionada ya no es v${a}lida o se cerr${o}. Actualiza la lista y vuelve a seleccionarla."
    Invoke-CaptureExpectingError -TraceRoot $traceRoot -Destination $dest2 -ExpectedError $closeError -Label 'Rechazo por ventana cerrada'
    Assert-That ((@(Get-BundleDirs $dest2)).Count -eq 1) 'Destino 2 conserva solo el bundle previo tras rechazos'
    Write-Host 'Rechazo por ventana cerrada confirmado en la interfaz; sin carpetas nuevas en destino 2.'

    Write-Section 'Resumen'
    Write-Host "Bundle 1 (superpuesto): $($bundle1Info.Name) sha256=$($bundle1Info.Sha256)"
    Write-Host "Bundle 2 (mismo destino): $($bundle2Info.Name) sha256=$($bundle2Info.Sha256)"
    Write-Host "Bundle 3 (destino 2): $($bundle3Info.Name) sha256=$($bundle3Info.Sha256)"
    Write-Host "Artefactos conservados en: $runDir"
    Write-Host "[RESULT] $script:Passed comprobaciones superadas, $script:Failed fallidas"
} catch {
    if ($script:Failed -eq 0) {
        $script:Failed = 1
    }
    Write-Host "[FAIL] $($_.Exception.Message)"
    if ($_.ScriptStackTrace) {
        Write-Host $_.ScriptStackTrace
    }
    Write-Host "[RESULT] $script:Passed comprobaciones superadas, $script:Failed fallidas"
    Write-Host "Artefactos de la ejecucion fallida: $runDir"
    $exitCode = 1
} finally {
    foreach ($process in @($overlay, $target, $trace)) {
        if ($null -ne $process) {
            try {
                $process.Refresh()
                if (-not $process.HasExited) {
                    $process.Kill()
                    [void]$process.WaitForExit(5000)
                }
            } catch {
            }
        }
    }
}

exit $exitCode
