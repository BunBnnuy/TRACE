<#
.SYNOPSIS
Verificacion offline de la consulta al servidor real trace-mcp con un paquete
de incidente sintetico exportado por trace-incident.

.DESCRIPTION
1. Compila (offline, con target temporal) el generador sintetico de
   tests/jump-repro/fixture-gen. No usa GUI ni escritorio.
2. Genera un paquete trace-incident-TRACE-JUMP-REPRO-01 valido con 5 capturas,
   4 clics y 4 observaciones UIA.
3. Ejecuta query-trace-mcp.ps1 contra el ejecutable real trace-mcp.exe por
   stdio, autorizando las 5 imagenes.
4. Comprueba de forma objetiva los JSON devueltos: resumen, 15 pasos, 4 clics
   automatizables, plan declarativo y evidencia de evento/imagen.

No modifica configuracion MCP, no abre ventanas, no usa red externa, no
controla el escritorio y no ejecuta modelos.

Ejemplo:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\jump-repro\verify-trace-mcp.ps1
#>
[CmdletBinding()]
param(
    [string]$TraceMcp = ''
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

function Quote-Arg {
    param([string]$Value)
    if ($Value -notmatch '[\s"]') {
        return $Value
    }
    return '"' + ($Value -replace '"', '\"') + '"'
}

$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$fixtureManifest = Join-Path $PSScriptRoot 'fixture-gen\Cargo.toml'
$queryScript = Join-Path $PSScriptRoot 'query-trace-mcp.ps1'
if (-not (Test-Path -LiteralPath $fixtureManifest -PathType Leaf)) {
    throw "No existe $fixtureManifest"
}
if ([string]::IsNullOrWhiteSpace($TraceMcp)) {
    $release = Join-Path $repoRoot 'crates\trace-mcp\target\release\trace-mcp.exe'
    $debug = Join-Path $repoRoot 'crates\trace-mcp\target\debug\trace-mcp.exe'
    if (Test-Path -LiteralPath $release -PathType Leaf) {
        $TraceMcp = $release
    } elseif (Test-Path -LiteralPath $debug -PathType Leaf) {
        $TraceMcp = $debug
    } else {
        throw 'No se encontro trace-mcp.exe. Compila crates\trace-mcp con cargo build --offline o pasa -TraceMcp.'
    }
}
$TraceMcp = [IO.Path]::GetFullPath($TraceMcp)
if (-not (Test-Path -LiteralPath $TraceMcp -PathType Leaf)) {
    throw "No existe trace-mcp.exe: $TraceMcp"
}

$hostPath = (Get-Process -Id $PID).Path
$tempRoot = Join-Path $env:TEMP ('trace-jump-repro-mcp-' + [Guid]::NewGuid().ToString('N'))
$targetDir = Join-Path $tempRoot 'cargo-target'
$outputParent = Join-Path $tempRoot 'paquete'
$queryOutput = Join-Path $tempRoot 'mcp-json'
[void][IO.Directory]::CreateDirectory($outputParent)

try {
    $previousTarget = $env:CARGO_TARGET_DIR
    $previousErrorPreference = $ErrorActionPreference
    $env:CARGO_TARGET_DIR = $targetDir
    try {
        $ErrorActionPreference = 'Continue'
        $buildOutput = & cargo build --offline --locked --manifest-path $fixtureManifest 2>&1
        $buildCode = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $previousErrorPreference
        if ($null -eq $previousTarget) {
            Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
        } else {
            $env:CARGO_TARGET_DIR = $previousTarget
        }
    }
    Write-Check ($buildCode -eq 0) 'compilacion offline del generador de paquete sintetico' (($buildOutput | Select-Object -Last 8 | Out-String).Trim())
    if ($buildCode -ne 0) {
        throw 'No se pudo compilar fixture-gen.'
    }

    $fixtureExe = Join-Path $targetDir 'debug\trace-jump-repro-fixture.exe'
    $package = (& $fixtureExe $outputParent | Select-Object -Last 1)
    Write-Check ($LASTEXITCODE -eq 0 -and (Test-Path -LiteralPath $package -PathType Container)) 'paquete sintetico exportado por trace-incident' ([string]$package)
    if (-not (Test-Path -LiteralPath $package -PathType Container)) {
        throw 'El generador no produjo el paquete.'
    }

    $queryStdOut = Join-Path $tempRoot 'query.stdout.txt'
    $queryStdErr = Join-Path $tempRoot 'query.stderr.txt'
    $queryArgs = @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Quote-Arg $queryScript),
        '-Package', (Quote-Arg $package),
        '-TraceMcp', (Quote-Arg $TraceMcp),
        '-AllowImage', 'captura-01,captura-02,captura-03,captura-04,captura-05',
        '-JsonOutputDirectory', (Quote-Arg $queryOutput)
    )
    $queryProcess = Start-Process -FilePath $hostPath -ArgumentList $queryArgs -NoNewWindow -Wait -PassThru -RedirectStandardOutput $queryStdOut -RedirectStandardError $queryStdErr
    $queryText = [IO.File]::ReadAllText($queryStdOut, [Text.Encoding]::UTF8)
    Write-Host $queryText.Trim()
    $queryErr = ''
    if (Test-Path -LiteralPath $queryStdErr) {
        $queryErr = [IO.File]::ReadAllText($queryStdErr, [Text.Encoding]::UTF8).Trim()
    }
    Write-Check ($queryProcess.ExitCode -eq 0) 'query-trace-mcp.ps1 contra servidor real por stdio' ("exit=$($queryProcess.ExitCode) $queryErr")

    $summaryPath = Join-Path $queryOutput 'summary.json'
    $stepsPath = Join-Path $queryOutput 'steps.json'
    $planPath = Join-Path $queryOutput 'plan-overview.json'
    $planStepsPath = Join-Path $queryOutput 'plan-steps.json'
    $eventPath = Join-Path $queryOutput 'evidence-step-000003.json'
    $imagePath = Join-Path $queryOutput 'evidence-first-image.json'
    foreach ($path in @($summaryPath, $stepsPath, $planPath, $planStepsPath, $eventPath, $imagePath)) {
        Write-Check (Test-Path -LiteralPath $path -PathType Leaf) "respuesta MCP guardada: $([IO.Path]::GetFileName($path))"
    }

    if ($queryProcess.ExitCode -eq 0) {
        $summary = Get-Content -LiteralPath $summaryPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $steps = Get-Content -LiteralPath $stepsPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $plan = Get-Content -LiteralPath $planPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $planSteps = Get-Content -LiteralPath $planStepsPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $event = Get-Content -LiteralPath $eventPath -Raw -Encoding UTF8 | ConvertFrom-Json
        $image = Get-Content -LiteralPath $imagePath -Raw -Encoding UTF8 | ConvertFrom-Json

        Write-Check ($summary.schema -eq 'trace-mcp-summary' -and $summary.package.session_id -eq 'TRACE-JUMP-REPRO-01' -and $summary.package.contract_version -eq '0.3') 'trace_summary: esquema, sesion y contrato'
        Write-Check ($summary.images.available -eq 5 -and $summary.images.authorized -eq 5 -and @($summary.images.items).Count -eq 5) 'trace_summary: cinco imagenes disponibles y autorizadas explicitamente'
        Write-Check ($summary.logs.available -eq 0 -and $summary.logs.authorized -eq 0) 'trace_summary: sin logs en el paquete sintetico'
        Write-Check ($summary.reproduction_plan.plan_complete -eq $true -and $summary.reproduction_plan.source_steps_total -eq 15) 'trace_summary: plan completo de 15 eventos'

        $clicks = @($steps.steps | Where-Object { $_.source.kind -eq 'click' })
        $automatable = @($steps.steps | Where-Object { $_.status -eq 'automatable' })
        $bugMarked = @($steps.steps | Where-Object { $_.source.bug_marked -eq $true })
        Write-Check ($steps.schema -eq 'trace-mcp-steps' -and $steps.returned -eq 15 -and $steps.filtered_total -eq 15 -and $steps.has_more -eq $false) 'trace_steps: pagina completa de 15 pasos'
        Write-Check ($clicks.Count -eq 4 -and $automatable.Count -eq 4) 'trace_steps: cuatro clics, todos automatizables con UIA' "clics=$($clicks.Count) automatizables=$($automatable.Count)"
        Write-Check ($bugMarked.Count -eq 1 -and $bugMarked[0].source.step_id -eq 'step-000009') 'trace_steps: un unico evento marcado como bug en step-000009'

        $names = @($automatable | ForEach-Object { $_.preferred_uia_locator.name.text })
        $ids = @($automatable | ForEach-Object { $_.preferred_uia_locator.automation_id.text })
        $expectedNames = @(
            'Adjuntar comprobante',
            ('Revisar direcci' + [char]0x00F3 + 'n'),
            'Aceptar condiciones',
            ('Registrar comprobaci' + [char]0x00F3 + 'n')
        )
        $expectedIds = @('TraceJump.AttachReceipt', 'TraceJump.ReviewAddress', 'TraceJump.AcceptTerms', 'TraceJump.RecordCheck')
        Write-Check (($names -join '|') -eq ($expectedNames -join '|')) 'trace_steps: nombres accesibles estables en orden de reproduccion' ($names -join '|')
        Write-Check (($ids -join '|') -eq ($expectedIds -join '|')) 'trace_steps: AutomationId estables en orden de reproduccion' ($ids -join '|')

        Write-Check ($plan.schema -eq 'trace-repro-plan-view' -and $plan.section -eq 'overview' -and $plan.plan.schema -eq 'trace-repro-plan') 'trace_reproduction_plan: vista overview valida'
        Write-Check ($plan.plan.execution.mode -eq 'declarative_only' -and $plan.plan.execution.auto_execute -eq $false -and $plan.plan.execution.requires_human_authorization -eq $true) 'trace_reproduction_plan: solo declarativo, sin auto ejecucion'
        Write-Check ($planSteps.schema -eq 'trace-repro-plan-view' -and $planSteps.pagination.total -eq 15 -and $planSteps.pagination.returned -eq 15 -and $planSteps.steps.Count -eq 15) 'trace_reproduction_plan: seccion steps devuelve 15 pasos'

        Write-Check ($event.schema -eq 'trace-mcp-evidence' -and $event.step.source.kind -eq 'click' -and $event.step.source.step_id -eq 'step-000003' -and $event.step.preferred_uia_locator.name.text -eq 'Adjuntar comprobante') 'trace_evidence event:step-000003: clic y control esperados'
        Write-Check ($image.kind -eq 'image' -and $image.authorization -eq 'explicit_id_at_startup' -and $image.image.inline_payload_included -eq $true -and $image.image.bytes -gt 0) 'trace_evidence image:captura-01: payload PNG inline autorizado'
    }
} finally {
    if (Test-Path -LiteralPath $tempRoot) {
        Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host ''
Write-Host ("[RESULT] verificacion trace-mcp: {0} superadas, {1} fallidas" -f $script:Passed, $script:Failed)
if ($script:Failed -gt 0) {
    exit 1
}
exit 0
