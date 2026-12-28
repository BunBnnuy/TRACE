<#
.SYNOPSIS
Automatizacion offline del caso tests/jump-repro: compila la app WinForms y
prueba el estado sintetico y el verificador sin lanzar ninguna ventana.

.DESCRIPTION
1. Analiza la sintaxis de los scripts PowerShell de tests/jump-repro.
2. Compila con csc.exe de .NET Framework 4.x la app WinForms sintetica en un
   directorio temporal, pero NO la ejecuta.
3. Compila y ejecuta el arnés de estado puro (sin WinForms, UIA, hooks ni
   escritorio) con las pruebas de bug determinista y modo corregido.
4. Emite artefactos JSON con el mismo nucleo de estado y comprueba el
   verificador independiente en casos positivos y negativos.

Si se pasa -AppOutputDirectory, copia la app ya compilada a ese directorio
para preparar una prueba manual/JUMP posterior; nunca la ejecuta.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\run-offline.ps1
#>
[CmdletBinding()]
param(
    [string]$AppOutputDirectory = ''
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$script:Passed = 0
$script:Failed = 0

function Write-Check {
    param([bool]$Condition, [string]$Name, [string]$Detail = '')
    if ($Condition) {
        $script:Passed++
        Write-Host "[PASS] $Name"
    } else {
        $script:Failed++
        $suffix = if ([string]::IsNullOrEmpty($Detail)) { '' } else { " :: $Detail" }
        Write-Host "[FAIL] $Name$suffix"
    }
}

function Invoke-CapturedProcess {
    param(
        [string]$FilePath,
        [string[]]$Arguments,
        [string]$WorkingDirectory
    )
    $stdoutPath = Join-Path $WorkingDirectory ([Guid]::NewGuid().ToString('N') + '.stdout.txt')
    $stderrPath = Join-Path $WorkingDirectory ([Guid]::NewGuid().ToString('N') + '.stderr.txt')
    $startParams = @{
        FilePath = $FilePath
        WorkingDirectory = $WorkingDirectory
        NoNewWindow = $true
        Wait = $true
        PassThru = $true
        RedirectStandardOutput = $stdoutPath
        RedirectStandardError = $stderrPath
    }
    if ($null -ne $Arguments -and $Arguments.Count -gt 0) {
        $startParams['ArgumentList'] = $Arguments
    }
    $process = Start-Process @startParams
    $stdout = ''
    $stderr = ''
    if (Test-Path -LiteralPath $stdoutPath) {
        $stdout = [IO.File]::ReadAllText($stdoutPath, [Text.Encoding]::UTF8)
    }
    if (Test-Path -LiteralPath $stderrPath) {
        $stderr = [IO.File]::ReadAllText($stderrPath, [Text.Encoding]::UTF8)
    }
    return [pscustomobject]@{
        ExitCode = $process.ExitCode
        StdOut = $stdout
        StdErr = $stderr
    }
}

function Quote-Arg {
    param([string]$Value)
    if ($Value -notmatch '[\s"]') {
        return $Value
    }
    return '"' + ($Value -replace '"', '\"') + '"'
}

if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
    throw 'Estas comprobaciones offline requieren Windows y csc.exe de .NET Framework 4.x.'
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$scriptFiles = @(Get-ChildItem -LiteralPath $PSScriptRoot -File -Filter '*.ps1' | Sort-Object Name)
foreach ($file in $scriptFiles) {
    $tokens = $null
    $parseErrors = $null
    [void][System.Management.Automation.Language.Parser]::ParseFile($file.FullName, [ref]$tokens, [ref]$parseErrors)
    $errors = @($parseErrors)
    $detail = ''
    if ($errors.Count -gt 0) {
        $detail = (($errors | ForEach-Object { "linea $($_.Extent.StartLineNumber): $($_.Message)" }) -join ' | ')
    }
    Write-Check ($errors.Count -eq 0) "sintaxis PowerShell: $($file.Name)" $detail
}

$stateSource = Join-Path $PSScriptRoot 'synthetic-state.cs'
$appSource = Join-Path $PSScriptRoot 'synthetic-app.cs'
$testsSource = Join-Path $PSScriptRoot 'state-tests.cs'
$verifier = Join-Path $PSScriptRoot 'verify-result.ps1'
foreach ($required in @($stateSource, $appSource, $testsSource, $verifier)) {
    Write-Check (Test-Path -LiteralPath $required -PathType Leaf) "archivo presente: $([IO.Path]::GetFileName($required))"
}

$appText = [IO.File]::ReadAllText($appSource, [Text.Encoding]::UTF8) + "`n" + [IO.File]::ReadAllText($stateSource, [Text.Encoding]::UTF8)
$forbiddenPatterns = @('SetWindowsHookEx', 'WH_MOUSE', 'SendInput', 'UIAutomation', 'System.Windows.Automation', 'Process.Start')
$foundForbidden = @()
foreach ($pattern in $forbiddenPatterns) {
    if ($appText.IndexOf($pattern, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        $foundForbidden += $pattern
    }
}
Write-Check ($foundForbidden.Count -eq 0) 'fuentes de la app sin hooks, SendInput, UIA ni lanzamiento de procesos' ($foundForbidden -join ', ')

$cscCandidates = @(
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'),
    (Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe')
)
$csc = $cscCandidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
Write-Check ($null -ne $csc) 'compilador csc.exe de .NET Framework 4.x presente'
if ($null -eq $csc) {
    Write-Host ("[RESULT] offline: {0} superadas, {1} fallidas" -f $script:Passed, $script:Failed)
    exit 1
}

$hostPath = (Get-Process -Id $PID).Path
$tempRoot = Join-Path $env:TEMP ('trace-jump-repro-offline-' + [Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($tempRoot)
$appExe = Join-Path $tempRoot 'TraceJumpReproSynthetic.exe'
$testsExe = Join-Path $tempRoot 'TraceJumpReproStateTests.exe'

try {
    $compileOutput = & $csc /nologo /codepage:65001 /optimize+ /target:winexe /out:$appExe /r:System.Windows.Forms.dll /r:System.Drawing.dll $appSource $stateSource 2>&1
    $appCompiled = ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $appExe -PathType Leaf))
    Write-Check $appCompiled 'compilacion app WinForms sintetica (sin ejecutar)' (($compileOutput | Out-String).Trim())

    $testCompileOutput = & $csc /nologo /codepage:65001 /optimize+ /target:exe /out:$testsExe $stateSource $testsSource 2>&1
    $testsCompiled = ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $testsExe -PathType Leaf))
    Write-Check $testsCompiled 'compilacion pruebas de estado puro (sin WinForms)' (($testCompileOutput | Out-String).Trim())

    if ($appCompiled -and $testsCompiled) {
        $stateRun = Invoke-CapturedProcess -FilePath $testsExe -Arguments @() -WorkingDirectory $tempRoot
        foreach ($line in @($stateRun.StdOut -split "`r?`n")) {
            if (-not [string]::IsNullOrWhiteSpace($line)) { Write-Host $line }
        }
        if (-not [string]::IsNullOrWhiteSpace($stateRun.StdErr)) { Write-Host $stateRun.StdErr }
        Write-Check ($stateRun.ExitCode -eq 0) 'pruebas de estado: bug determinista, fixed y archivo JSON' "exit=$($stateRun.ExitCode)"

        $buggyJson = Join-Path $tempRoot 'buggy.json'
        $fixedJson = Join-Path $tempRoot 'fixed.json'
        $emitBuggy = Invoke-CapturedProcess -FilePath $testsExe -Arguments @('--emit', 'buggy', $buggyJson) -WorkingDirectory $tempRoot
        $emitFixed = Invoke-CapturedProcess -FilePath $testsExe -Arguments @('--emit', 'fixed', $fixedJson) -WorkingDirectory $tempRoot
        Write-Check ($emitBuggy.ExitCode -eq 0 -and (Test-Path -LiteralPath $buggyJson)) 'emision de artefacto buggy para verificador'
        Write-Check ($emitFixed.ExitCode -eq 0 -and (Test-Path -LiteralPath $fixedJson)) 'emision de artefacto fixed para verificador'

        function Invoke-Verifier {
            param([string]$Path, [string]$Mode)
            $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Quote-Arg $verifier), '-ResultPath', (Quote-Arg $Path), '-Mode', $Mode)
            return Invoke-CapturedProcess -FilePath $hostPath -Arguments $arguments -WorkingDirectory $tempRoot
        }

        $okBuggy = Invoke-Verifier -Path $buggyJson -Mode 'buggy'
        Write-Check ($okBuggy.ExitCode -eq 0) 'verificador: buggy esperado -> EXITO (0)' ("exit=$($okBuggy.ExitCode) " + $okBuggy.StdOut.Trim())
        $okFixed = Invoke-Verifier -Path $fixedJson -Mode 'fixed'
        Write-Check ($okFixed.ExitCode -eq 0) 'verificador: fixed esperado -> EXITO (0)' ("exit=$($okFixed.ExitCode) " + $okFixed.StdOut.Trim())

        $crossOne = Invoke-Verifier -Path $buggyJson -Mode 'fixed'
        Write-Check ($crossOne.ExitCode -eq 1) 'verificador: buggy evaluado como fixed -> FALLO (1)' ("exit=$($crossOne.ExitCode)")
        $crossTwo = Invoke-Verifier -Path $fixedJson -Mode 'buggy'
        Write-Check ($crossTwo.ExitCode -eq 1) 'verificador: fixed evaluado como buggy -> FALLO (1)' ("exit=$($crossTwo.ExitCode)")

        $missing = Invoke-Verifier -Path (Join-Path $tempRoot 'no-existe.json') -Mode 'buggy'
        Write-Check ($missing.ExitCode -eq 2) 'verificador: artefacto ausente -> INCONCLUSO (2)' ("exit=$($missing.ExitCode)")

        $invalidJson = Join-Path $tempRoot 'invalido.json'
        [IO.File]::WriteAllText($invalidJson, '{', (New-Object Text.UTF8Encoding($false)))
        $invalid = Invoke-Verifier -Path $invalidJson -Mode 'buggy'
        Write-Check ($invalid.ExitCode -eq 1) 'verificador: JSON invalido -> FALLO (1)' ("exit=$($invalid.ExitCode)")

        $wrongSequence = Join-Path $tempRoot 'secuencia-cambiada.json'
        $tampered = [IO.File]::ReadAllText($buggyJson, [Text.Encoding]::UTF8).Replace('TraceJump.AcceptTerms', 'TraceJump.ReviewAddress')
        [IO.File]::WriteAllText($wrongSequence, $tampered, (New-Object Text.UTF8Encoding($false)))
        $badSeq = Invoke-Verifier -Path $wrongSequence -Mode 'buggy'
        Write-Check ($badSeq.ExitCode -eq 1) 'verificador: secuencia alterada -> FALLO (1)' ("exit=$($badSeq.ExitCode)")

        if (-not [string]::IsNullOrWhiteSpace($AppOutputDirectory)) {
            $destination = [IO.Path]::GetFullPath($AppOutputDirectory)
            [void][IO.Directory]::CreateDirectory($destination)
            $published = Join-Path $destination 'TraceJumpReproSynthetic.exe'
            Copy-Item -LiteralPath $appExe -Destination $published -Force
            Write-Host "[INFO] app compilada copiada sin ejecutar: $published"
        }
    } else {
        $script:Failed++
    }
} finally {
    if (Test-Path -LiteralPath $tempRoot) {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ''
Write-Host ("[RESULT] offline tests/jump-repro: {0} superadas, {1} fallidas" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) {
    exit 1
}
exit 0
