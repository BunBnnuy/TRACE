<#
.SYNOPSIS
Valida un bundle de sesion manual TRACE v0.3 (con UIA) o v0.2 (sin UIA)
contra el contrato real de crates/trace-evidence, sin usar el escritorio.

.DESCRIPTION
Por defecto valida un bundle completo: session.json, session.md y los PNG
referenciados (firma, dimensiones IHDR y SHA-256). Con -SelfTest ejecuta
pruebas sinteticas positivas y negativas en un directorio temporal, sin GUI,
sin hooks, sin raton y sin inspeccionar ventanas.

Ejemplos:
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\uia\validate-uia-session.ps1 -SelfTest
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File tests\uia\validate-uia-session.ps1 -BundlePath C:\ruta\TRACE-... -ExpectedContract 0.3
#>
[CmdletBinding()]
param(
    [string]$BundlePath = '',
    [ValidateSet('Auto', '0.3', '0.2')]
    [string]$ExpectedContract = 'Auto',
    [string[]]$ForbiddenStrings = @(),
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$script:AllowedControlTypes = @(
    'Button', 'Calendar', 'CheckBox', 'ComboBox', 'Edit', 'Hyperlink', 'Image',
    'ListItem', 'List', 'Menu', 'MenuBar', 'MenuItem', 'ProgressBar',
    'RadioButton', 'ScrollBar', 'Slider', 'Spinner', 'StatusBar', 'Tab',
    'TabItem', 'Text', 'ToolBar', 'ToolTip', 'Tree', 'TreeItem', 'Custom',
    'Group', 'Thumb', 'DataGrid', 'DataItem', 'Document', 'SplitButton',
    'Window', 'Pane', 'Header', 'HeaderItem', 'Table', 'TitleBar', 'Separator',
    'SemanticZoom', 'AppBar'
)
$script:EditableTypes = @('Edit', 'Document', 'ComboBox', 'Spinner')
$script:NameOmissions = @('password_field', 'editable_field', 'sensitive_text', 'content_text', 'non_label_control')
$script:CaptureStatuses = @('captured', 'timeout', 'unsupported', 'target_changed', 'provider_error', 'queue_full', 'stopped')
$script:AfterStatuses = @('linked', 'ambiguous_overlap', 'paused', 'window_changed', 'capture_failed', 'stopped', 'target_closed', 'limit_reached')
$script:ForbiddenKeys = @('value', 'screen_x', 'screen_y', 'absolute_x', 'absolute_y', 'screenX', 'screenY', 'screen_rect', 'absolute_rect')
$script:OnePixelPngBase64 = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII='

function Add-Err {
    param($Errors, [string]$Message)
    [void]$Errors.Add($Message)
}

function Test-IsObject {
    param($Value)
    if ($null -eq $Value) { return $false }
    return ($Value -is [System.Management.Automation.PSCustomObject])
}

function Has-Prop {
    param($Object, [string]$Name)
    if (-not (Test-IsObject $Object)) { return $false }
    return ($null -ne $Object.PSObject.Properties[$Name])
}

function Get-Prop {
    param($Object, [string]$Name)
    if (-not (Test-IsObject $Object)) { return $null }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    return ,$property.Value
}

function Test-UInt {
    param($Value)
    if ($null -eq $Value -or $Value -is [bool] -or $Value -is [string]) { return $false }
    if (-not ($Value -is [int] -or $Value -is [long] -or $Value -is [int16] -or $Value -is [byte])) { return $false }
    return ([long]$Value -ge 0)
}

function Test-BoolValue {
    param($Value)
    return ($Value -is [bool])
}

function Test-HasSensitiveContent {
    param([string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return $false }
    if ($Value -match '(?i)PRIVATE KEY-----') { return $true }
    if ($Value -match '(?i)[\\/]Users[\\/][^\\/"''<>\s]+') { return $true }
    if ($Value -match '(?i)\b(password|passwd|pwd|passcode|secret|secreto|token|api[_-]?key|bearer|authorization)\b\s*[:=]\s*\S+') { return $true }
    if ($Value -match '(?i)\b(bearer|basic)\s+[A-Za-z0-9._~+/=-]{6,}') { return $true }
    if ($Value -match 'eyJ[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}') { return $true }
    if ($Value -match '\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|sk-[A-Za-z0-9_-]{16,}|glpat-[A-Za-z0-9_-]{20,}|npm_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16})\b') { return $true }
    if ($Value -match '(?i)https?://[^/\s:@]+:[^/\s@]+@') { return $true }
    return $false
}

function Test-SensitiveName {
    param([string]$Value)
    if ([string]::IsNullOrEmpty($Value)) { return $false }
    if (Test-HasSensitiveContent $Value) { return $true }
    if ($Value.Contains('@')) { return $true }
    if ($Value.Contains('://')) { return $true }
    $lower = $Value.ToLowerInvariant()
    if ($lower -match '(^|[^a-z0-9])(password|passwd|pwd|passcode|secret|secreto|token|credencial|credenciales|credential|credentials|contrasena|cookie|bearer|cvv|otp|pin)([^a-z0-9]|$)') { return $true }
    if ($lower -match 'contrase') { return $true }
    $run = 0
    foreach ($ch in $lower.ToCharArray()) {
        if ($ch -ge '0' -and $ch -le '9') {
            $run++
            if ($run -ge 8) { return $true }
        } else {
            $run = 0
        }
    }
    return $false
}

function Test-Text {
    param($Errors, [string]$Field, $Value, [int]$MaxChars, [bool]$AllowNewlines = $false)
    if ($Value -isnot [string]) {
        Add-Err $Errors "${Field}: se esperaba texto"
        return
    }
    if ($Value.Trim().Length -eq 0) {
        Add-Err $Errors "${Field}: no puede estar vacio"
        return
    }
    if ($Value.Length -gt $MaxChars) {
        Add-Err $Errors "${Field}: supera $MaxChars caracteres"
        return
    }
    if ($AllowNewlines) {
        if ($Value -match '[\x00-\x08\x0B\x0C\x0E-\x1F\x7F]') {
            Add-Err $Errors "${Field}: caracter de control no permitido"
            return
        }
    } else {
        if ($Value -match '[\x00-\x1F\x7F]') {
            Add-Err $Errors "${Field}: se esperaba texto de una sola linea"
            return
        }
    }
    if (Test-HasSensitiveContent $Value) {
        Add-Err $Errors "${Field}: posible secreto sin redactar"
    }
}

function Test-OptionalText {
    param($Errors, [string]$Field, $Object, [string]$Name, [int]$MaxChars, [bool]$AllowNewlines = $false)
    if (Has-Prop $Object $Name) {
        Test-Text $Errors "$Field.$Name" (Get-Prop $Object $Name) $MaxChars $AllowNewlines
    }
}

function Test-UnknownKeys {
    param($Errors, [string]$Field, $Object, [string[]]$Allowed)
    if (-not (Test-IsObject $Object)) {
        Add-Err $Errors "${Field}: se esperaba objeto"
        return
    }
    foreach ($property in @($Object.PSObject.Properties)) {
        if ($Allowed -notcontains $property.Name) {
            Add-Err $Errors "$Field.$($property.Name): campo desconocido"
        }
    }
}

function Test-RequiredKeys {
    param($Errors, [string]$Field, $Object, [string[]]$Required)
    if (-not (Test-IsObject $Object)) { return }
    foreach ($name in $Required) {
        if (-not (Has-Prop $Object $name)) {
            Add-Err $Errors "$Field.$name`: campo obligatorio ausente"
        }
    }
}

function Test-BoolField {
    param($Errors, [string]$Field, $Object, [string]$Name, [bool]$Expected)
    if (-not (Has-Prop $Object $Name)) {
        Add-Err $Errors "$Field.$Name`: campo obligatorio ausente"
        return
    }
    $value = Get-Prop $Object $Name
    if (-not (Test-BoolValue $value)) {
        Add-Err $Errors "$Field.$Name`: se esperaba booleano"
        return
    }
    if ($value -ne $Expected) {
        Add-Err $Errors "$Field.$Name`: valor no permitido"
    }
}

function Test-Identifier {
    param($Errors, [string]$Field, $Value)
    if ($Value -isnot [string]) {
        Add-Err $Errors "$Field`: se esperaba identificador"
        return
    }
    if ($Value.Length -lt 1 -or $Value.Length -gt 64 -or $Value -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$') {
        Add-Err $Errors "$Field`: identificador no valido"
        return
    }
    if (Test-HasSensitiveContent $Value) {
        Add-Err $Errors "$Field`: identificador con posible secreto"
    }
}

function Test-Timestamp {
    param($Errors, [string]$Field, $Value)
    if ($Value -isnot [string]) {
        Add-Err $Errors "$Field`: se esperaba timestamp UTC"
        return
    }
    if ($Value -notmatch '^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,9})?Z$') {
        Add-Err $Errors "$Field`: timestamp UTC RFC 3339 no valido"
        return
    }
    try {
        $basePart = $Value.Substring(0, 19)
        [void][datetime]::ParseExact(
            $basePart,
            'yyyy-MM-ddTHH:mm:ss',
            [Globalization.CultureInfo]::InvariantCulture,
            [Globalization.DateTimeStyles]::None
        )
    } catch {
        Add-Err $Errors "$Field`: fecha u hora imposible"
    }
}

function Test-EnvironmentAndApplication {
    param($Errors, $Document)
    $envField = 'environment'
    $environment = Get-Prop $Document 'environment'
    $envAllowed = @('os_version', 'os_build', 'locale', 'display_scale_percent')
    Test-UnknownKeys $Errors $envField $environment $envAllowed
    if (Test-IsObject $environment) {
        Test-RequiredKeys $Errors $envField $environment @('os_version')
        if (Has-Prop $environment 'os_version') { Test-Text $Errors 'environment.os_version' (Get-Prop $environment 'os_version') 240 $false }
        foreach ($optional in @('os_build', 'locale')) {
            if (Has-Prop $environment $optional) {
                Test-Text $Errors "environment.$optional" (Get-Prop $environment $optional) 240 $false
            }
        }
        if (Has-Prop $environment 'display_scale_percent') {
            $scale = Get-Prop $environment 'display_scale_percent'
            if (-not (Test-UInt $scale) -or [long]$scale -lt 25 -or [long]$scale -gt 500) {
                Add-Err $Errors 'environment.display_scale_percent: fuera de rango 25..500'
            }
        }
    }

    $app = Get-Prop $Document 'application'
    $appAllowed = @('name', 'version', 'executable')
    Test-UnknownKeys $Errors 'application' $app $appAllowed
    if (Test-IsObject $app) {
        Test-RequiredKeys $Errors 'application' $app @('name')
        if (Has-Prop $app 'name') { Test-Text $Errors 'application.name' (Get-Prop $app 'name') 240 $false }
        Test-OptionalText $Errors 'application' $app 'version' 240 $false
        if (Has-Prop $app 'executable') {
            $executable = Get-Prop $app 'executable'
            Test-Text $Errors 'application.executable' $executable 240 $false
            if ($executable -is [string]) {
                $validShape = (-not $executable.StartsWith('.')) -and (-not $executable.EndsWith('.')) -and
                    (-not $executable.Contains('..')) -and ($executable -match '^[A-Za-z0-9._-]+$')
                if (-not $validShape) {
                    Add-Err $Errors 'application.executable: forma de ejecutable no valida'
                }
            }
        }
    }
}

function Test-Policies {
    param($Errors, $Document, [bool]$IsV03)
    $capture = Get-Prop $Document 'capture_policy'
    $captureAllowed = @('minimum_log_level', 'max_uia_nodes', 'redact_secrets')
    Test-UnknownKeys $Errors 'capture_policy' $capture $captureAllowed
    if (Test-IsObject $capture) {
        Test-RequiredKeys $Errors 'capture_policy' $capture $captureAllowed
        $level = Get-Prop $capture 'minimum_log_level'
        if ($level -isnot [string] -or @('debug', 'info', 'warning', 'error') -notcontains $level) {
            Add-Err $Errors 'capture_policy.minimum_log_level: valor no permitido'
        }
        $nodes = Get-Prop $capture 'max_uia_nodes'
        if (-not (Test-UInt $nodes) -or [long]$nodes -lt 1 -or [long]$nodes -gt 500) {
            Add-Err $Errors 'capture_policy.max_uia_nodes: fuera de rango 1..500'
        }
        Test-BoolField $Errors 'capture_policy' $capture 'redact_secrets' $true
    }

    $interaction = Get-Prop $Document 'interaction_policy'
    $interactionAllowed = @('buttons', 'target_scope', 'relative_coordinates', 'collects_keyboard', 'collects_text', 'collects_clipboard', 'collects_pointer_path')
    Test-UnknownKeys $Errors 'interaction_policy' $interaction $interactionAllowed
    if (Test-IsObject $interaction) {
        Test-RequiredKeys $Errors 'interaction_policy' $interaction $interactionAllowed
        $buttons = Get-Prop $interaction 'buttons'
        if ($buttons -isnot [System.Array]) {
            Add-Err $Errors 'interaction_policy.buttons: se esperaba arreglo'
        } else {
            $names = @($buttons | ForEach-Object { [string]$_ })
            $hasLeft = $names -contains 'left'
            $hasRight = $names -contains 'right'
            if ($names.Count -ne 2 -or -not $hasLeft -or -not $hasRight) {
                Add-Err $Errors 'interaction_policy.buttons: solo left y right'
            }
        }
        $scope = Get-Prop $interaction 'target_scope'
        if ($scope -ne 'target_and_children') {
            Add-Err $Errors 'interaction_policy.target_scope: valor no permitido'
        }
        Test-BoolField $Errors 'interaction_policy' $interaction 'relative_coordinates' $true
        Test-BoolField $Errors 'interaction_policy' $interaction 'collects_keyboard' $false
        Test-BoolField $Errors 'interaction_policy' $interaction 'collects_text' $false
        Test-BoolField $Errors 'interaction_policy' $interaction 'collects_clipboard' $false
        Test-BoolField $Errors 'interaction_policy' $interaction 'collects_pointer_path' $false
    }

    if ($IsV03) {
        $uia = Get-Prop $Document 'uia_policy'
        $uiaAllowed = @('opt_in', 'target_scope', 'collects_values', 'collects_keyboard', 'collects_text', 'collects_clipboard', 'collects_pointer_path', 'excludes_sensitive_text', 'excludes_passwords', 'excludes_editable_field_names')
        Test-UnknownKeys $Errors 'uia_policy' $uia $uiaAllowed
        if (Test-IsObject $uia) {
            Test-RequiredKeys $Errors 'uia_policy' $uia $uiaAllowed
            Test-BoolField $Errors 'uia_policy' $uia 'opt_in' $true
            $scope = Get-Prop $uia 'target_scope'
            if ($scope -ne 'target_window_and_pid') {
                Add-Err $Errors 'uia_policy.target_scope: valor no permitido'
            }
            foreach ($field in @('collects_values', 'collects_keyboard', 'collects_text', 'collects_clipboard', 'collects_pointer_path')) {
                Test-BoolField $Errors 'uia_policy' $uia $field $false
            }
            foreach ($field in @('excludes_sensitive_text', 'excludes_passwords', 'excludes_editable_field_names')) {
                Test-BoolField $Errors 'uia_policy' $uia $field $true
            }
        }
    }
}

function Test-PngPath {
    param($Errors, [string]$Field, $Value)
    if ($Value -isnot [string]) {
        Add-Err $Errors "$Field`: se esperaba ruta relativa PNG"
        return
    }
    if ($Value.Length -eq 0 -or $Value.Length -gt 240) {
        Add-Err $Errors "$Field`: longitud de ruta no valida"
        return
    }
    if ($Value -notmatch '^[A-Za-z0-9._/-]+$' -or $Value.Contains('\') -or $Value.StartsWith('/') -or $Value.Contains('..') -or $Value.Contains(':') -or $Value.Contains('%')) {
        Add-Err $Errors "$Field`: ruta relativa PNG no segura"
        return
    }
    if ($Value -notmatch '\.png$') {
        Add-Err $Errors "$Field`: se esperaba extension .png"
        return
    }
    $segments = $Value.Split('/')
    if ($segments.Length -gt 16) {
        Add-Err $Errors "$Field`: demasiados segmentos"
        return
    }
    foreach ($segment in $segments) {
        if ($segment.Length -eq 0 -or $segment.Length -gt 80 -or $segment -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$' -or $segment.EndsWith('.')) {
            Add-Err $Errors "$Field`: segmento de ruta no valido"
            return
        }
    }
    if (Test-HasSensitiveContent $Value) {
        Add-Err $Errors "$Field`: ruta con posible secreto"
    }
}

function Test-ScreenshotCatalog {
    param($Errors, $Document)
    $map = @{}
    $ids = @()
    $shots = Get-Prop $Document 'screenshots'
    if ($shots -isnot [System.Array]) {
        Add-Err $Errors 'screenshots: se esperaba arreglo'
        return [pscustomobject]@{ ById = $map; Ids = $ids }
    }
    if ($shots.Length -gt 500) {
        Add-Err $Errors 'screenshots: supera 500 entradas'
    }
    $allowed = @('id', 'path', 'caption', 'width', 'height', 'sha256')
    for ($index = 0; $index -lt $shots.Length; $index++) {
        $shot = $shots[$index]
        $field = "screenshots[$index]"
        Test-UnknownKeys $Errors $field $shot $allowed
        if (-not (Test-IsObject $shot)) { continue }
        Test-RequiredKeys $Errors $field $shot @('id', 'path')
        $id = Get-Prop $shot 'id'
        if ($null -ne $id) {
            Test-Identifier $Errors "$field.id" $id
            if ($id -is [string]) {
                if ($map.ContainsKey($id)) {
                    Add-Err $Errors "$field.id`: identificador duplicado"
                } else {
                    $map[$id] = $shot
                    $ids += $id
                }
            }
        }
        if (Has-Prop $shot 'path') {
            Test-PngPath $Errors "$field.path" (Get-Prop $shot 'path')
        }
        Test-OptionalText $Errors $field $shot 'caption' 400 $false
        $hasWidth = Has-Prop $shot 'width'
        $hasHeight = Has-Prop $shot 'height'
        if ($hasWidth -ne $hasHeight) {
            Add-Err $Errors "$field`: width y height deben aparecer juntos"
        } elseif ($hasWidth) {
            $width = Get-Prop $shot 'width'
            $height = Get-Prop $shot 'height'
            if (-not (Test-UInt $width) -or -not (Test-UInt $height) -or [long]$width -lt 1 -or [long]$height -lt 1 -or [long]$width -gt 32768 -or [long]$height -gt 32768) {
                Add-Err $Errors "$field`: dimensiones fuera de rango"
            }
        }
        if (Has-Prop $shot 'sha256') {
            $digest = Get-Prop $shot 'sha256'
            if ($digest -isnot [string] -or $digest -notmatch '^[0-9a-f]{64}$') {
                Add-Err $Errors "$field.sha256: digest no valido"
            }
        }
    }
    return [pscustomobject]@{ ById = $map; Ids = $ids }
}

function Test-Control {
    param($Errors, [string]$Field, $Control, $ClickEvent)
    $allowed = @('automation_id', 'control_type', 'name', 'name_omitted', 'state', 'rect')
    Test-UnknownKeys $Errors $Field $Control $allowed
    if (-not (Test-IsObject $Control)) { return }
    Test-RequiredKeys $Errors $Field $Control @('control_type', 'state', 'rect')

    $controlType = Get-Prop $Control 'control_type'
    if ($controlType -isnot [string] -or $script:AllowedControlTypes -notcontains $controlType) {
        Add-Err $Errors "$Field.control_type`: tipo de control no admitido"
    }
    $isEditable = ($controlType -is [string]) -and ($script:EditableTypes -contains $controlType)

    if (Has-Prop $Control 'automation_id') {
        $automationId = Get-Prop $Control 'automation_id'
        Test-Text $Errors "$Field.automation_id" $automationId 240 $false
        if ($automationId -is [string] -and (Test-SensitiveName $automationId)) {
            Add-Err $Errors "$Field.automation_id`: AutomationId sensible no permitido"
        }
    }

    $hasName = Has-Prop $Control 'name'
    $hasOmission = Has-Prop $Control 'name_omitted'
    if ($hasName) {
        $name = Get-Prop $Control 'name'
        Test-Text $Errors "$Field.name" $name 400 $false
        if ($name -is [string] -and (Test-SensitiveName $name)) {
            Add-Err $Errors "$Field.name`: nombre de control sensible"
        }
        if ($isEditable) {
            Add-Err $Errors "$Field.name`: los campos editables no pueden incluir nombre"
        }
        if ($hasOmission) {
            Add-Err $Errors "$Field.name`: un nombre incluido no puede declararse omitido"
        }
    }
    if ($hasOmission) {
        $omission = Get-Prop $Control 'name_omitted'
        if ($omission -isnot [string] -or $script:NameOmissions -notcontains $omission) {
            Add-Err $Errors "$Field.name_omitted`: motivo de omision no valido"
        }
        if ($isEditable -and $omission -is [string] -and @('editable_field', 'password_field') -notcontains $omission) {
            Add-Err $Errors "$Field.name_omitted`: motivo incoherente para campo editable"
        }
    }

    $state = Get-Prop $Control 'state'
    $stateAllowed = @('enabled', 'focused', 'selected', 'expanded', 'checked', 'offscreen', 'read_only')
    Test-UnknownKeys $Errors "$Field.state" $state $stateAllowed
    if (Test-IsObject $state) {
        Test-RequiredKeys $Errors "$Field.state" $state @('enabled')
        foreach ($property in @($state.PSObject.Properties)) {
            if ($stateAllowed -contains $property.Name -and -not (Test-BoolValue $property.Value)) {
                Add-Err $Errors "$Field.state.$($property.Name): se esperaba booleano"
            }
        }
    }

    $rect = Get-Prop $Control 'rect'
    $rectAllowed = @('x', 'y', 'width', 'height')
    Test-UnknownKeys $Errors "$Field.rect" $rect $rectAllowed
    if (Test-IsObject $rect) {
        Test-RequiredKeys $Errors "$Field.rect" $rect $rectAllowed
        $x = Get-Prop $rect 'x'
        $y = Get-Prop $rect 'y'
        $width = Get-Prop $rect 'width'
        $height = Get-Prop $rect 'height'
        $vals = @($x, $y, $width, $height)
        $allUInt = $true
        foreach ($v in $vals) { if (-not (Test-UInt $v)) { $allUInt = $false } }
        if (-not $allUInt) {
            Add-Err $Errors "$Field.rect`: coordenadas no validas"
        } else {
            if ([long]$width -eq 0 -or [long]$height -eq 0) {
                Add-Err $Errors "$Field.rect`: dimensiones deben ser positivas"
            }
            foreach ($v in $vals) {
                if ([long]$v -gt 100000) {
                    Add-Err $Errors "$Field.rect`: valor fuera de rango"
                }
            }
            if ($null -ne $ClickEvent) {
                $targetWidth = Get-Prop $ClickEvent 'target_width'
                $targetHeight = Get-Prop $ClickEvent 'target_height'
                if ((Test-UInt $targetWidth) -and (Test-UInt $targetHeight)) {
                    $right = [long]$x + [long]$width
                    $bottom = [long]$y + [long]$height
                    if ($right -gt [long]$targetWidth -or $bottom -gt [long]$targetHeight) {
                        Add-Err $Errors "$Field.rect`: rectangulo fuera del objetivo del clic"
                    }
                }
            }
        }
    }
}

function Test-SessionObject {
    param($Document, [string]$ExpectedContract = 'Auto')
    $errors = New-Object System.Collections.ArrayList
    if (-not (Test-IsObject $Document)) {
        Add-Err $errors 'session: se esperaba objeto JSON'
        return $errors.ToArray()
    }
    $version = Get-Prop $Document 'contract_version'
    if ($version -isnot [string] -or @('0.2', '0.3') -notcontains $version) {
        Add-Err $errors 'contract_version: se esperaba 0.2 o 0.3'
        return $errors.ToArray()
    }
    if ($ExpectedContract -ne 'Auto' -and $version -ne $ExpectedContract) {
        Add-Err $errors "contract_version: se esperaba $ExpectedContract"
    }
    $isV03 = ($version -eq '0.3')

    $rootAllowed = if ($isV03) {
        @('contract_version', 'session_id', 'title', 'captured_at', 'environment', 'application', 'capture_policy', 'interaction_policy', 'uia_policy', 'screenshots', 'events')
    } else {
        @('contract_version', 'session_id', 'title', 'captured_at', 'environment', 'application', 'capture_policy', 'interaction_policy', 'screenshots', 'events')
    }
    Test-UnknownKeys $errors 'session' $Document $rootAllowed
    Test-RequiredKeys $errors 'session' $Document $rootAllowed

    $sessionId = Get-Prop $Document 'session_id'
    Test-Identifier $errors 'session_id' $sessionId
    if ($sessionId -is [string] -and $sessionId -notmatch '^TRACE-\d{8}-\d{6}(-\d+)?$') {
        Add-Err $errors 'session_id: no sigue el formato TRACE-AAAAMMDD-HHMMSS'
    }
    if (Has-Prop $Document 'title') { Test-Text $errors 'title' (Get-Prop $Document 'title') 200 $false }
    if (Has-Prop $Document 'captured_at') { Test-Timestamp $errors 'captured_at' (Get-Prop $Document 'captured_at') }
    Test-EnvironmentAndApplication $errors $Document
    Test-Policies $errors $Document $isV03

    $catalog = Test-ScreenshotCatalog $errors $Document
    $screenshotById = $catalog.ById

    $eventsValue = Get-Prop $Document 'events'
    $events = @()
    if ($eventsValue -isnot [System.Array]) {
        Add-Err $errors 'events: se esperaba arreglo'
    } else {
        $events = @($eventsValue)
    }
    if ($events.Count -eq 0) {
        Add-Err $errors 'events: linea temporal vacia'
    }
    if ($events.Count -gt 10000) {
        Add-Err $errors 'events: supera 10000 eventos'
    }

    $eventIds = @{}
    $eventById = @{}
    $screenshotTimes = @{}
    $clickInfos = New-Object System.Collections.ArrayList
    $observationInfos = New-Object System.Collections.ArrayList
    $prevMs = [long]-1

    for ($index = 0; $index -lt $events.Count; $index++) {
        $wrapper = $events[$index]
        $field = "events[$index]"
        $wrapperAllowed = if ($isV03) { @('event_id', 'at_ms', 'event') } else { @('at_ms', 'event') }
        Test-UnknownKeys $errors $field $wrapper $wrapperAllowed
        if (-not (Test-IsObject $wrapper)) { continue }
        Test-RequiredKeys $errors $field $wrapper $wrapperAllowed

        $eventId = $null
        if ($isV03) {
            $eventId = Get-Prop $wrapper 'event_id'
            Test-Identifier $errors "$field.event_id" $eventId
            if ($eventId -is [string]) {
                if ($eventIds.ContainsKey($eventId)) {
                    Add-Err $errors "$field.event_id`: identificador de evento duplicado"
                } else {
                    $eventIds[$eventId] = $index
                }
            }
        }
        $atMs = Get-Prop $wrapper 'at_ms'
        if (-not (Test-UInt $atMs)) {
            Add-Err $errors "$field.at_ms`: entero no negativo requerido"
            continue
        }
        if ([long]$atMs -lt $prevMs) {
            Add-Err $errors "$field.at_ms`: eventos fuera de orden"
        }
        $prevMs = [long]$atMs

        $event = Get-Prop $wrapper 'event'
        if (-not (Test-IsObject $event)) {
            Add-Err $errors "$field.event`: se esperaba objeto"
            continue
        }
        $type = Get-Prop $event 'type'
        if ($type -isnot [string]) {
            Add-Err $errors "$field.event.type`: tipo ausente"
            continue
        }
        if ($isV03) {
            $eventById[$eventId] = [pscustomobject]@{
                Index = $index
                AtMs = [long]$atMs
                EventId = $eventId
                Event = $event
                IsClick = ($type -eq 'click')
            }
        }

        switch ($type) {
            'marker' {
                Test-UnknownKeys $errors "$field.event" $event @('type', 'kind', 'label')
                Test-RequiredKeys $errors "$field.event" $event @('kind', 'label')
                $kind = Get-Prop $event 'kind'
                if ($kind -isnot [string] -or @('start', 'step', 'checkpoint', 'anomaly', 'end') -notcontains $kind) {
                    Add-Err $errors "$field.event.kind`: marcador no valido"
                }
                if (Has-Prop $event 'label') {
                    Test-Text $errors "$field.event.label" (Get-Prop $event 'label') 400 $false
                }
            }
            'screenshot' {
                Test-UnknownKeys $errors "$field.event" $event @('type', 'screenshot_id')
                Test-RequiredKeys $errors "$field.event" $event @('screenshot_id')
                $sid = Get-Prop $event 'screenshot_id'
                Test-Identifier $errors "$field.event.screenshot_id" $sid
                if ($sid -is [string]) {
                    if (-not $screenshotById.ContainsKey($sid)) {
                        Add-Err $errors "$field.event.screenshot_id`: captura inexistente"
                    }
                    if ($screenshotTimes.ContainsKey($sid)) {
                        Add-Err $errors "$field.event.screenshot_id`: captura referenciada mas de una vez"
                    } else {
                        $screenshotTimes[$sid] = [long]$atMs
                    }
                }
            }
            'click' {
                $clickAllowed = if ($isV03) {
                    @('type', 'button', 'x', 'y', 'target_width', 'target_height', 'hit', 'before_screenshot_id', 'after_capture', 'uia_observation_id')
                } else {
                    @('type', 'button', 'x', 'y', 'target_width', 'target_height', 'hit', 'before_screenshot_id', 'after_capture')
                }
                Test-UnknownKeys $errors "$field.event" $event $clickAllowed
                $requiredClick = @('type', 'button', 'x', 'y', 'target_width', 'target_height', 'hit', 'after_capture')
                if ($isV03) { $requiredClick += 'uia_observation_id' }
                Test-RequiredKeys $errors "$field.event" $event $requiredClick
                $button = Get-Prop $event 'button'
                if ($button -isnot [string] -or @('left', 'right') -notcontains $button) {
                    Add-Err $errors "$field.event.button`: boton no valido"
                }
                $hit = Get-Prop $event 'hit'
                if ($hit -isnot [string] -or @('target', 'child') -notcontains $hit) {
                    Add-Err $errors "$field.event.hit`: zona no valida"
                }
                $x = Get-Prop $event 'x'
                $y = Get-Prop $event 'y'
                $tw = Get-Prop $event 'target_width'
                $th = Get-Prop $event 'target_height'
                if (-not (Test-UInt $tw) -or -not (Test-UInt $th) -or [long]$tw -lt 1 -or [long]$th -lt 1 -or [long]$tw -gt 32768 -or [long]$th -gt 32768) {
                    Add-Err $errors "$field.event`: dimensiones de objetivo fuera de rango"
                } elseif (-not (Test-UInt $x) -or -not (Test-UInt $y) -or [long]$x -ge [long]$tw -or [long]$y -ge [long]$th) {
                    Add-Err $errors "$field.event`: coordenada relativa fuera del objetivo"
                }
                if ($isV03) {
                    if (Has-Prop $event 'uia_observation_id') {
                        $obsRef = Get-Prop $event 'uia_observation_id'
                        Test-Identifier $errors "$field.event.uia_observation_id" $obsRef
                    }
                }
                [void]$clickInfos.Add([pscustomobject]@{
                    Index = $index
                    AtMs = [long]$atMs
                    EventId = $eventId
                    Event = $event
                    TargetWidth = $tw
                    TargetHeight = $th
                })
            }
            'uia_observation' {
                if (-not $isV03) {
                    Add-Err $errors "$field.event.type`: uia_observation no existe en v0.2"
                    continue
                }
                Test-UnknownKeys $errors "$field.event" $event @('type', 'click_event_id', 'status', 'control')
                Test-RequiredKeys $errors "$field.event" $event @('click_event_id', 'status')
                $clickRef = Get-Prop $event 'click_event_id'
                Test-Identifier $errors "$field.event.click_event_id" $clickRef
                $status = Get-Prop $event 'status'
                if ($status -isnot [string] -or $script:CaptureStatuses -notcontains $status) {
                    Add-Err $errors "$field.event.status`: estado UIA no valido"
                }
                $hasControl = Has-Prop $event 'control'
                if ($status -eq 'captured' -and -not $hasControl) {
                    Add-Err $errors "$field.event.control`: una observacion capturada requiere control"
                }
                if ($status -ne 'captured' -and $hasControl) {
                    Add-Err $errors "$field.event.control`: una observacion degradada no puede incluir control"
                }
                [void]$observationInfos.Add([pscustomobject]@{
                    Index = $index
                    AtMs = [long]$atMs
                    EventId = $eventId
                    Event = $event
                    ClickRef = $clickRef
                    Status = $status
                    HasControl = $hasControl
                })
            }
            default {
                Add-Err $errors "$field.event.type`: tipo de evento desconocido"
            }
        }
    }

    foreach ($clickInfo in $clickInfos) {
        $click = $clickInfo.Event
        $field = "events[$($clickInfo.Index)].event"
        $beforeId = $null
        if (Has-Prop $click 'before_screenshot_id') {
            $beforeId = Get-Prop $click 'before_screenshot_id'
            Test-Identifier $errors "$field.before_screenshot_id" $beforeId
            if ($beforeId -is [string]) {
                if (-not $screenshotById.ContainsKey($beforeId)) {
                    Add-Err $errors "$field.before_screenshot_id`: captura inexistente"
                } elseif (-not $screenshotTimes.ContainsKey($beforeId)) {
                    Add-Err $errors "$field.before_screenshot_id`: captura previa sin evento temporal"
                } elseif ([long]$screenshotTimes[$beforeId] -gt $clickInfo.AtMs) {
                    Add-Err $errors "$field.before_screenshot_id`: captura previa posterior al clic"
                }
            }
        }

        $after = Get-Prop $click 'after_capture'
        Test-UnknownKeys $errors "$field.after_capture" $after @('status', 'screenshot_id', 'captured_at_ms')
        if (-not (Test-IsObject $after)) { continue }
        Test-RequiredKeys $errors "$field.after_capture" $after @('status')
        $status = Get-Prop $after 'status'
        if ($status -isnot [string] -or $script:AfterStatuses -notcontains $status) {
            Add-Err $errors "$field.after_capture.status`: estado no valido"
            continue
        }
        if ($status -eq 'linked') {
            if (-not (Has-Prop $after 'screenshot_id')) {
                Add-Err $errors "$field.after_capture.screenshot_id`: captura vinculada requiere screenshot_id"
            }
            if (-not (Has-Prop $after 'captured_at_ms')) {
                Add-Err $errors "$field.after_capture.captured_at_ms`: captura vinculada requiere captured_at_ms"
            }
            $afterId = Get-Prop $after 'screenshot_id'
            $capturedAt = Get-Prop $after 'captured_at_ms'
            Test-Identifier $errors "$field.after_capture.screenshot_id" $afterId
            if (-not (Test-UInt $capturedAt)) {
                Add-Err $errors "$field.after_capture.captured_at_ms`: entero no negativo requerido"
            }
            if ($afterId -is [string]) {
                if (-not $screenshotById.ContainsKey($afterId)) {
                    Add-Err $errors "$field.after_capture.screenshot_id`: captura inexistente"
                } else {
                    if (-not $screenshotTimes.ContainsKey($afterId)) {
                        Add-Err $errors "$field.after_capture.screenshot_id`: captura posterior sin evento temporal"
                    } elseif ((Test-UInt $capturedAt)) {
                        if ([long]$screenshotTimes[$afterId] -ne [long]$capturedAt) {
                            Add-Err $errors "$field.after_capture.captured_at_ms`: no coincide con el evento screenshot"
                        }
                        if ([long]$capturedAt -le $clickInfo.AtMs) {
                            Add-Err $errors "$field.after_capture.captured_at_ms`: debe ser estrictamente posterior al clic"
                        }
                    }
                    $shot = $screenshotById[$afterId]
                    if ((Has-Prop $shot 'width') -and (Has-Prop $shot 'height')) {
                        $shotWidth = Get-Prop $shot 'width'
                        $shotHeight = Get-Prop $shot 'height'
                        if ((Test-UInt $shotWidth) -and (Test-UInt $shotHeight) -and (Test-UInt $clickInfo.TargetWidth) -and (Test-UInt $clickInfo.TargetHeight)) {
                            if ([long]$shotWidth -ne [long]$clickInfo.TargetWidth -or [long]$shotHeight -ne [long]$clickInfo.TargetHeight) {
                                Add-Err $errors "$field.after_capture.screenshot_id`: dimensiones posteriores no coinciden con el clic"
                            }
                        }
                    }
                }
            }
        } else {
            if (Has-Prop $after 'screenshot_id') {
                Add-Err $errors "$field.after_capture`: captura no vinculada no debe declarar screenshot_id"
            }
            if (Has-Prop $after 'captured_at_ms') {
                Add-Err $errors "$field.after_capture`: captura no vinculada no debe declarar captured_at_ms"
            }
        }
    }

    $observationByEventId = @{}
    $observationsByClick = @{}
    foreach ($observationInfo in $observationInfos) {
        $observation = $observationInfo.Event
        $field = "events[$($observationInfo.Index)].event"
        $clickReference = $observationInfo.ClickRef
        $clickEntry = $null
        if ($clickReference -is [string]) {
            if (-not $eventById.ContainsKey($clickReference)) {
                Add-Err $errors "$field.click_event_id`: referencia a evento inexistente"
            } else {
                $clickEntry = $eventById[$clickReference]
                if (-not $clickEntry.IsClick) {
                    Add-Err $errors "$field.click_event_id`: debe referenciar un evento click"
                    $clickEntry = $null
                }
            }
        }
        if ($null -ne $clickEntry) {
            if ($clickEntry.Index -ge $observationInfo.Index) {
                Add-Err $errors "$field.click_event_id`: el clic debe ser anterior a la observacion"
            }
            if ($observationInfo.AtMs -lt $clickEntry.AtMs) {
                Add-Err $errors "$field.at_ms`: la observacion debe ser simultanea o posterior al clic"
            }
            $clickObsRef = Get-Prop $clickEntry.Event 'uia_observation_id'
            if ($clickObsRef -ne $observationInfo.EventId) {
                Add-Err $errors "$field.click_event_id`: el clic no referencia reciprocamente esta observacion"
            }
            if ($observationsByClick.ContainsKey($clickReference)) {
                Add-Err $errors "$field.click_event_id`: mas de una observacion para el mismo clic"
            } else {
                $observationsByClick[$clickReference] = $observationInfo.EventId
            }
        }
        if ($observationInfo.HasControl) {
            $clickEventForControl = $null
            if ($null -ne $clickEntry) { $clickEventForControl = $clickEntry.Event }
            Test-Control $errors "$field.control" (Get-Prop $observation 'control') $clickEventForControl
        }
        if ($observationInfo.EventId -is [string]) {
            $observationByEventId[$observationInfo.EventId] = $observationInfo
        }
    }

    if ($isV03) {
        foreach ($clickInfo in $clickInfos) {
            $clickObsRef = Get-Prop $clickInfo.Event 'uia_observation_id'
            if ($clickObsRef -isnot [string]) {
                Add-Err $errors "events[$($clickInfo.Index)].event.uia_observation_id`: observacion UIA obligatoria ausente"
                continue
            }
            if (-not $observationByEventId.ContainsKey($clickObsRef)) {
                Add-Err $errors "events[$($clickInfo.Index)].event.uia_observation_id`: referencia a observacion inexistente"
            } else {
                $observationInfo = $observationByEventId[$clickObsRef]
                if ($observationInfo.ClickRef -ne $clickInfo.EventId) {
                    Add-Err $errors "events[$($clickInfo.Index)].event.uia_observation_id`: referencia reciproca inconsistente"
                }
            }
        }
        foreach ($key in @($observationsByClick.Keys)) {
            # Sin errores adicionales: la reciprocidad ya se comprobo por clic.
        }
    }

    return $errors.ToArray()
}

function Test-ForbiddenKeys {
    param($Errors, $Node, [string]$Path)
    if ($null -eq $Node) { return }
    if ($Node -is [System.Array]) {
        for ($index = 0; $index -lt $Node.Length; $index++) {
            Test-ForbiddenKeys $Errors $Node[$index] "$Path[$index]"
        }
        return
    }
    if (-not (Test-IsObject $Node)) { return }
    foreach ($property in @($Node.PSObject.Properties)) {
        $name = $property.Name
        if ($script:ForbiddenKeys -contains $name) {
            Add-Err $Errors "clave prohibida en $Path.$name"
        }
        Test-ForbiddenKeys $Errors $property.Value "$Path.$name"
    }
}

function Test-JsonDocument {
    param([string]$Raw, [string]$ExpectedContract = 'Auto', [string[]]$ForbiddenStrings = @())
    $errors = New-Object System.Collections.ArrayList
    if ([string]::IsNullOrWhiteSpace($Raw)) {
        Add-Err $errors 'session.json: contenido vacio'
        return $errors.ToArray()
    }
    if (-not $Raw.EndsWith("`n")) {
        Add-Err $errors 'session.json: debe terminar con salto de linea'
    }
    if ($Raw -notmatch '^\{\r?\n  "contract_version": "0\.[23]"') {
        Add-Err $errors 'session.json: formato pretty con contract_version en la primera propiedad no cumplido'
    }
    if ($ExpectedContract -eq '0.3' -and $Raw -notmatch '^\{\r?\n  "contract_version": "0\.3"') {
        Add-Err $errors 'session.json: no declara contract_version 0.3 al inicio'
    }
    if ($ExpectedContract -eq '0.2' -and $Raw -notmatch '^\{\r?\n  "contract_version": "0\.2"') {
        Add-Err $errors 'session.json: no declara contract_version 0.2 al inicio'
    }
    $document = $null
    try {
        $document = $Raw | ConvertFrom-Json
    } catch {
        Add-Err $errors 'session.json: JSON invalido'
        return $errors.ToArray()
    }
    $objectErrors = @(Test-SessionObject $document $ExpectedContract)
    foreach ($message in $objectErrors) { Add-Err $errors $message }
    Test-ForbiddenKeys $errors $document 'session'
    foreach ($forbidden in $ForbiddenStrings) {
        if (-not [string]::IsNullOrEmpty($forbidden) -and $Raw.Contains($forbidden)) {
            Add-Err $errors 'session.json: contiene una cadena ficticia prohibida para esta prueba'
        }
    }
    return $errors.ToArray()
}

function Test-PngFile {
    param($Errors, [string]$Field, [string]$FullPath, $Shot)
    if (-not (Test-Path -LiteralPath $FullPath -PathType Leaf)) {
        Add-Err $Errors "$Field`: PNG referenciado inexistente"
        return
    }
    $bytes = [IO.File]::ReadAllBytes($FullPath)
    if ($bytes.Length -lt 24) {
        Add-Err $Errors "$Field`: PNG demasiado corto"
        return
    }
    $signature = @(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
    for ($i = 0; $i -lt 8; $i++) {
        if ($bytes[$i] -ne $signature[$i]) {
            Add-Err $Errors "$Field`: firma PNG no valida"
            return
        }
    }
    $chunkType = [Text.Encoding]::ASCII.GetString($bytes, 12, 4)
    if ($chunkType -ne 'IHDR') {
        Add-Err $Errors "$Field`: primer chunk PNG no es IHDR"
        return
    }
    $width = ([long]$bytes[16] -shl 24) -bor ([long]$bytes[17] -shl 16) -bor ([long]$bytes[18] -shl 8) -bor [long]$bytes[19]
    $height = ([long]$bytes[20] -shl 24) -bor ([long]$bytes[21] -shl 16) -bor ([long]$bytes[22] -shl 8) -bor [long]$bytes[23]
    if ($width -lt 1 -or $height -lt 1 -or $width -gt 32768 -or $height -gt 32768) {
        Add-Err $Errors "$Field`: dimensiones IHDR fuera de rango"
    }
    if ((Has-Prop $Shot 'width') -and (Has-Prop $Shot 'height')) {
        $jsonWidth = Get-Prop $Shot 'width'
        $jsonHeight = Get-Prop $Shot 'height'
        if ((Test-UInt $jsonWidth) -and (Test-UInt $jsonHeight)) {
            if ($width -ne [long]$jsonWidth -or $height -ne [long]$jsonHeight) {
                Add-Err $Errors "$Field`: dimensiones IHDR no coinciden con el catalogo"
            }
        }
    }
    if (Has-Prop $Shot 'sha256') {
        $expectedDigest = Get-Prop $Shot 'sha256'
        if ($expectedDigest -is [string]) {
            $sha = [Security.Cryptography.SHA256]::Create()
            try {
                $digestBytes = $sha.ComputeHash($bytes)
                $actual = ([BitConverter]::ToString($digestBytes) -replace '-', '').ToLowerInvariant()
            } finally {
                $sha.Dispose()
            }
            if ($actual -ne $expectedDigest) {
                Add-Err $Errors "$Field`: SHA-256 no coincide con session.json"
            }
        }
    }
}

function Test-Bundle {
    param([string]$Path, [string]$ExpectedContract = 'Auto', [string[]]$ForbiddenStrings = @())
    $errors = New-Object System.Collections.ArrayList
    if (-not (Test-Path -LiteralPath $Path -PathType Container)) {
        Add-Err $errors 'bundle: directorio inexistente'
        return $errors.ToArray()
    }
    $resolved = [IO.Path]::GetFullPath($Path).TrimEnd('\', '/')
    $jsonPath = [IO.Path]::Combine($resolved, 'session.json')
    $mdPath = [IO.Path]::Combine($resolved, 'session.md')
    $shotsDir = [IO.Path]::Combine($resolved, 'screenshots')
    if (-not (Test-Path -LiteralPath $jsonPath -PathType Leaf)) {
        Add-Err $errors 'bundle: falta session.json'
        return $errors.ToArray()
    }
    if (-not (Test-Path -LiteralPath $mdPath -PathType Leaf)) {
        Add-Err $errors 'bundle: falta session.md'
    }
    $raw = [IO.File]::ReadAllText($jsonPath, [Text.Encoding]::UTF8)
    foreach ($message in @(Test-JsonDocument $raw $ExpectedContract $ForbiddenStrings)) {
        Add-Err $errors $message
    }

    $document = $null
    try { $document = $raw | ConvertFrom-Json } catch { $document = $null }
    if (-not (Test-IsObject $document)) {
        return $errors.ToArray()
    }
    $folderName = [IO.Path]::GetFileName($resolved)
    $sessionId = Get-Prop $document 'session_id'
    if ($sessionId -is [string] -and $folderName -ne $sessionId) {
        Add-Err $errors 'bundle: el nombre de carpeta no coincide con session_id'
    }

    $screenshots = Get-Prop $document 'screenshots'
    $shotList = @()
    if ($screenshots -is [System.Array]) { $shotList = @($screenshots) }
    $expectedPaths = @{}
    foreach ($shot in $shotList) {
        if (-not (Test-IsObject $shot)) { continue }
        $sid = Get-Prop $shot 'id'
        $relative = Get-Prop $shot 'path'
        if ($relative -is [string]) {
            $normalized = $relative.Replace('/', '\')
            $expectedPaths[$normalized] = $shot
            $full = [IO.Path]::Combine($resolved, $normalized)
            Test-PngFile $errors "screenshots[$sid].path" $full $shot
        }
    }

    if (Test-Path -LiteralPath $shotsDir -PathType Container) {
        $diskFiles = @(Get-ChildItem -LiteralPath $shotsDir -Recurse -File -Force)
        if ($shotList.Count -eq 0) {
            Add-Err $errors 'bundle: carpeta screenshots presente sin capturas en el catalogo'
        }
        foreach ($file in $diskFiles) {
            $rel = 'screenshots\' + $file.FullName.Substring(([IO.Path]::GetFullPath($shotsDir).TrimEnd('\') + '\').Length)
            if (-not $expectedPaths.ContainsKey($rel)) {
                Add-Err $errors "bundle: PNG no referenciado en el catalogo ($($rel.Replace('\','/')))"
            }
        }
    } elseif ($shotList.Count -gt 0) {
        Add-Err $errors 'bundle: falta carpeta screenshots'
    }

    $entries = @(Get-ChildItem -LiteralPath $resolved -Force)
    $allowedEntries = @('session.json', 'session.md', 'screenshots')
    foreach ($entry in $entries) {
        if ($allowedEntries -notcontains $entry.Name) {
            Add-Err $errors "bundle: entrada inesperada ($($entry.Name))"
        }
    }

    if (Test-Path -LiteralPath $mdPath -PathType Leaf) {
        $markdown = [IO.File]::ReadAllText($mdPath, [Text.Encoding]::UTF8)
        if (-not $markdown.EndsWith("`n")) {
            Add-Err $errors 'session.md: debe terminar con salto de linea'
        }
        foreach ($forbidden in $ForbiddenStrings) {
            if (-not [string]::IsNullOrEmpty($forbidden) -and $markdown.Contains($forbidden)) {
                Add-Err $errors 'session.md: contiene una cadena ficticia prohibida para esta prueba'
            }
        }
        $version = Get-Prop $document 'contract_version'
        if ($version -eq '0.3') {
            if ($markdown -notmatch '# TRACE · Sesión manual con UIA `') {
                Add-Err $errors 'session.md: encabezado v0.3 no valido'
            }
            if (-not $markdown.Contains('- **Contrato:** `0.3`')) {
                Add-Err $errors 'session.md: no declara contrato 0.3'
            }
            if (-not $markdown.Contains('## Referencias PNG') -or -not $markdown.Contains('## Línea temporal')) {
                Add-Err $errors 'session.md: faltan secciones esperadas'
            }
            if (-not $markdown.Contains('UI Automation')) {
                Add-Err $errors 'session.md: falta resumen de UI Automation'
            }
            foreach ($shot in $shotList) {
                if (Test-IsObject $shot) {
                    $pathValue = Get-Prop $shot 'path'
                    if ($pathValue -is [string] -and -not $markdown.Contains($pathValue)) {
                        Add-Err $errors 'session.md: falta referencia a una captura del catalogo'
                    }
                }
            }
            $eventList = Get-Prop $document 'events'
            if ($eventList -is [System.Array]) {
                foreach ($wrapper in $eventList) {
                    if (-not (Test-IsObject $wrapper)) { continue }
                    $ev = Get-Prop $wrapper 'event'
                    if (-not (Test-IsObject $ev)) { continue }
                    if ((Get-Prop $ev 'type') -eq 'uia_observation') {
                        $status = Get-Prop $ev 'status'
                        if ($status -eq 'captured') {
                            if (-not $markdown.Contains('- **Estado UIA:** capturado')) {
                                Add-Err $errors 'session.md: falta estado UIA capturado'
                            }
                        } elseif ($status -is [string]) {
                            $needle = '- **Estado UIA:** no disponible (`' + $status + '`)'
                            if (-not $markdown.Contains($needle)) {
                                Add-Err $errors 'session.md: falta estado UIA degradado esperado'
                            }
                        }
                    }
                }
            }
        } elseif ($version -eq '0.2') {
            if ($markdown -notmatch '# TRACE · Sesión manual `') {
                Add-Err $errors 'session.md: encabezado v0.2 no valido'
            }
            if (-not $markdown.Contains('- **Contrato:** `0.2`')) {
                Add-Err $errors 'session.md: no declara contrato 0.2'
            }
            foreach ($forbiddenMarker in @('uia_observation', 'uia_policy', 'Observación UIA', 'UI Automation')) {
                if ($markdown.Contains($forbiddenMarker)) {
                    Add-Err $errors 'session.md: v0.2 contiene marcadores UIA'
                }
            }
        }
    }
    return $errors.ToArray()
}

function ConvertTo-Pretty2Json {
    param($Object)
    $json = $Object | ConvertTo-Json -Depth 100
    $lines = $json -split "`r?`n"
    $out = New-Object System.Collections.ArrayList
    foreach ($line in $lines) {
        $normalized = $line -replace '^(\s*"[^"]+"):  ', '$1: '
        if ($normalized -match '^( +)(.*)$') {
            $spaces = [int]($matches[1].Length / 2)
            [void]$out.Add((' ' * $spaces) + $matches[2])
        } else {
            [void]$out.Add($normalized)
        }
    }
    return (($out.ToArray() -join "`n") + "`n")
}

function Copy-Doc {
    param($Document)
    return (($Document | ConvertTo-Json -Depth 100) | ConvertFrom-Json)
}

function Find-SelEvent {
    param($Document, [string]$EventId)
    foreach ($wrapper in $Document.events) {
        if ($wrapper.event_id -eq $EventId) { return $wrapper }
    }
    return $null
}

function New-SelState {
    return [pscustomobject]@{ enabled = $true; focused = $false; selected = $false; offscreen = $false; read_only = $false }
}

function New-SelRect {
    return [pscustomobject]@{ x = 0; y = 0; width = 1; height = 1 }
}

function New-SelButtonControl {
    return [pscustomobject]@{
        automation_id = 'btnGuardar'
        control_type = 'Button'
        name = 'Guardar cambios'
        state = (New-SelState)
        rect = (New-SelRect)
    }
}

function New-SelEditControl {
    param([string]$AutomationId, [string]$Omission)
    return [pscustomobject]@{
        automation_id = $AutomationId
        control_type = 'Edit'
        name_omitted = $Omission
        state = (New-SelState)
        rect = (New-SelRect)
    }
}

function New-SelClickEvent {
    param([string]$Button, [string]$AfterStatus, [string]$AfterId = '', [int]$CapturedAt = 0, [string]$ObsId = '', [bool]$IsV03 = $true, [int]$AtMs = 0)
    $after = [pscustomobject]@{ status = $AfterStatus }
    if ($AfterStatus -eq 'linked') {
        $after | Add-Member -NotePropertyName screenshot_id -NotePropertyValue $AfterId
        $after | Add-Member -NotePropertyName captured_at_ms -NotePropertyValue $CapturedAt
    }
    $click = [pscustomobject]@{
        type = 'click'
        button = $Button
        x = 0
        y = 0
        target_width = 1
        target_height = 1
        hit = 'child'
        after_capture = $after
    }
    if ($IsV03) {
        $click | Add-Member -NotePropertyName uia_observation_id -NotePropertyValue $ObsId
    }
    return $click
}

function New-SelV03Doc {
    $events = New-Object System.Collections.ArrayList
    [void]$events.Add([pscustomobject]@{ event_id = 'evt_0001'; at_ms = 0; event = [pscustomobject]@{ type = 'marker'; kind = 'start'; label = 'Inicio de la sesion manual' } })
    [void]$events.Add([pscustomobject]@{ event_id = 'evt_0002'; at_ms = 0; event = [pscustomobject]@{ type = 'screenshot'; screenshot_id = 'captura-01' } })
    [void]$events.Add([pscustomobject]@{ event_id = 'evt_0003'; at_ms = 100; event = (New-SelClickEvent -Button 'left' -AfterStatus 'linked' -AfterId 'captura-02' -CapturedAt 400 -ObsId 'evt_0004' -AtMs 100) })
    [void]$events.Add([pscustomobject]@{ event_id = 'evt_0004'; at_ms = 150; event = [pscustomobject]@{ type = 'uia_observation'; click_event_id = 'evt_0003'; status = 'captured'; control = (New-SelButtonControl) } })
    [void]$events.Add([pscustomobject]@{ event_id = 'evt_0005'; at_ms = 400; event = [pscustomobject]@{ type = 'screenshot'; screenshot_id = 'captura-02' } })
    $nextId = 6
    $nextAt = 500
    $capturedControls = @(
        (New-SelEditControl -AutomationId 'txtNombre' -Omission 'editable_field'),
        (New-SelEditControl -AutomationId 'txtClave' -Omission 'password_field')
    )
    $capturedButtons = @('right', 'left')
    for ($i = 0; $i -lt $capturedControls.Count; $i++) {
        $clickId = ('evt_{0:0000}' -f $nextId); $nextId++
        $obsId = ('evt_{0:0000}' -f $nextId); $nextId++
        [void]$events.Add([pscustomobject]@{ event_id = $clickId; at_ms = $nextAt; event = (New-SelClickEvent -Button $capturedButtons[$i] -AfterStatus 'stopped' -ObsId $obsId -AtMs $nextAt) })
        $nextAt += 10
        [void]$events.Add([pscustomobject]@{ event_id = $obsId; at_ms = $nextAt; event = [pscustomobject]@{ type = 'uia_observation'; click_event_id = $clickId; status = 'captured'; control = $capturedControls[$i] } })
        $nextAt += 90
    }
    foreach ($degraded in @('timeout', 'unsupported', 'target_changed', 'provider_error', 'queue_full', 'stopped')) {
        $clickId = ('evt_{0:0000}' -f $nextId); $nextId++
        $obsId = ('evt_{0:0000}' -f $nextId); $nextId++
        [void]$events.Add([pscustomobject]@{ event_id = $clickId; at_ms = $nextAt; event = (New-SelClickEvent -Button 'left' -AfterStatus 'stopped' -ObsId $obsId -AtMs $nextAt) })
        $nextAt += 10
        [void]$events.Add([pscustomobject]@{ event_id = $obsId; at_ms = $nextAt; event = [pscustomobject]@{ type = 'uia_observation'; click_event_id = $clickId; status = $degraded } })
        $nextAt += 90
    }
    $endId = ('evt_{0:0000}' -f $nextId)
    [void]$events.Add([pscustomobject]@{ event_id = $endId; at_ms = ($nextAt + 100); event = [pscustomobject]@{ type = 'marker'; kind = 'end'; label = 'Fin de la sesion manual' } })

    $pngBytes = [Convert]::FromBase64String($script:OnePixelPngBase64)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $digest = ([BitConverter]::ToString($sha.ComputeHash($pngBytes)) -replace '-', '').ToLowerInvariant() } finally { $sha.Dispose() }
    return [pscustomobject][ordered]@{
        contract_version = '0.3'
        session_id = 'TRACE-20261228-120000'
        title = 'Sesion manual sintetica v0.3'
        captured_at = '2026-12-28T12:00:00.000Z'
        environment = [pscustomobject][ordered]@{ os_version = 'Windows 10.0'; os_build = '26300' }
        application = [pscustomobject][ordered]@{ name = 'TraceUiaSynthetic.exe'; executable = 'TraceUiaSynthetic.exe' }
        capture_policy = [pscustomobject][ordered]@{ minimum_log_level = 'info'; max_uia_nodes = 100; redact_secrets = $true }
        interaction_policy = [pscustomobject][ordered]@{
            buttons = @('left', 'right'); target_scope = 'target_and_children'; relative_coordinates = $true
            collects_keyboard = $false; collects_text = $false; collects_clipboard = $false; collects_pointer_path = $false
        }
        uia_policy = [pscustomobject][ordered]@{
            opt_in = $true; target_scope = 'target_window_and_pid'; collects_values = $false
            collects_keyboard = $false; collects_text = $false; collects_clipboard = $false; collects_pointer_path = $false
            excludes_sensitive_text = $true; excludes_passwords = $true; excludes_editable_field_names = $true
        }
        screenshots = @(
            [pscustomobject][ordered]@{ id = 'captura-01'; path = 'screenshots/01-inicial.png'; caption = 'Captura sintetica'; width = 1; height = 1; sha256 = $digest },
            [pscustomobject][ordered]@{ id = 'captura-02'; path = 'screenshots/02-tras-clic.png'; caption = 'Captura sintetica posterior'; width = 1; height = 1; sha256 = $digest }
        )
        events = $events.ToArray()
    }
}

function New-SelV02Doc {
    $events = New-Object System.Collections.ArrayList
    [void]$events.Add([pscustomobject]@{ at_ms = 0; event = [pscustomobject]@{ type = 'marker'; kind = 'start'; label = 'Inicio de la sesion manual' } })
    [void]$events.Add([pscustomobject]@{ at_ms = 0; event = [pscustomobject]@{ type = 'screenshot'; screenshot_id = 'captura-01' } })
    [void]$events.Add([pscustomobject]@{ at_ms = 100; event = (New-SelClickEvent -Button 'left' -AfterStatus 'linked' -AfterId 'captura-02' -CapturedAt 400 -IsV03 $false -AtMs 100) })
    [void]$events.Add([pscustomobject]@{ at_ms = 400; event = [pscustomobject]@{ type = 'screenshot'; screenshot_id = 'captura-02' } })
    [void]$events.Add([pscustomobject]@{ at_ms = 500; event = [pscustomobject]@{ type = 'marker'; kind = 'end'; label = 'Fin de la sesion manual' } })
    $pngBytes = [Convert]::FromBase64String($script:OnePixelPngBase64)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $digest = ([BitConverter]::ToString($sha.ComputeHash($pngBytes)) -replace '-', '').ToLowerInvariant() } finally { $sha.Dispose() }
    return [pscustomobject][ordered]@{
        contract_version = '0.2'
        session_id = 'TRACE-20261228-120000'
        title = 'Sesion manual sintetica v0.2'
        captured_at = '2026-12-28T12:00:00.000Z'
        environment = [pscustomobject][ordered]@{ os_version = 'Windows 10.0'; os_build = '26300' }
        application = [pscustomobject][ordered]@{ name = 'TraceUiaSynthetic.exe'; executable = 'TraceUiaSynthetic.exe' }
        capture_policy = [pscustomobject][ordered]@{ minimum_log_level = 'info'; max_uia_nodes = 100; redact_secrets = $true }
        interaction_policy = [pscustomobject][ordered]@{
            buttons = @('left', 'right'); target_scope = 'target_and_children'; relative_coordinates = $true
            collects_keyboard = $false; collects_text = $false; collects_clipboard = $false; collects_pointer_path = $false
        }
        screenshots = @(
            [pscustomobject][ordered]@{ id = 'captura-01'; path = 'screenshots/01-inicial.png'; caption = 'Captura sintetica'; width = 1; height = 1; sha256 = $digest },
            [pscustomobject][ordered]@{ id = 'captura-02'; path = 'screenshots/02-tras-clic.png'; caption = 'Captura sintetica posterior'; width = 1; height = 1; sha256 = $digest }
        )
        events = $events.ToArray()
    }
}

function New-SelMarkdown {
    param($Document)
    $lines = New-Object System.Collections.ArrayList
    if ($Document.contract_version -eq '0.3') {
        [void]$lines.Add('# TRACE · Sesión manual con UIA `' + $Document.session_id + '`')
    } else {
        [void]$lines.Add('# TRACE · Sesión manual `' + $Document.session_id + '`')
    }
    [void]$lines.Add('')
    [void]$lines.Add('## Resumen')
    [void]$lines.Add('')
    [void]$lines.Add('- **Contrato:** `' + $Document.contract_version + '`')
    if ($Document.contract_version -eq '0.3') {
        [void]$lines.Add('- **UI Automation:** opt-in · ámbito ventana/PID objetivo · sin valores.')
    }
    [void]$lines.Add('')
    [void]$lines.Add('## Referencias PNG')
    [void]$lines.Add('')
    foreach ($shot in $Document.screenshots) {
        [void]$lines.Add('- `' + $shot.id + '` — `' + $shot.path + '` — ' + $shot.width + '×' + $shot.height + ' px')
    }
    [void]$lines.Add('')
    [void]$lines.Add('## Línea temporal')
    [void]$lines.Add('')
    foreach ($wrapper in $Document.events) {
        $ev = $wrapper.event
        if ($ev.type -eq 'uia_observation') {
            if ($ev.status -eq 'captured') {
                [void]$lines.Add('### `00:00:00.000` · Observación UIA')
                [void]$lines.Add('')
                [void]$lines.Add('- **Estado UIA:** capturado')
            } else {
                [void]$lines.Add('### `00:00:00.000` · Observación UIA')
                [void]$lines.Add('')
                [void]$lines.Add('- **Estado UIA:** no disponible (`' + $ev.status + '`)')
            }
            [void]$lines.Add('')
        }
    }
    return (($lines.ToArray() -join "`n") + "`n")
}

function Write-SelBundle {
    param([string]$Root, [string]$CaseName, $Document)
    $sessionId = $Document.session_id
    $bundle = [IO.Path]::Combine([IO.Path]::Combine($Root, $CaseName), $sessionId)
    [void][IO.Directory]::CreateDirectory($bundle)
    [void][IO.Directory]::CreateDirectory([IO.Path]::Combine($bundle, 'screenshots'))
    $pngBytes = [Convert]::FromBase64String($script:OnePixelPngBase64)
    foreach ($shot in $Document.screenshots) {
        $rel = $shot.path.Replace('/', '\')
        [IO.File]::WriteAllBytes([IO.Path]::Combine($bundle, $rel), $pngBytes)
    }
    $raw = ConvertTo-Pretty2Json $Document
    [IO.File]::WriteAllText([IO.Path]::Combine($bundle, 'session.json'), $raw, (New-Object Text.UTF8Encoding($false)))
    $md = New-SelMarkdown $Document
    [IO.File]::WriteAllText([IO.Path]::Combine($bundle, 'session.md'), $md, (New-Object Text.UTF8Encoding($false)))
    return $bundle
}

function Invoke-SelfTest {
    $root = [IO.Path]::Combine([IO.Path]::GetTempPath(), ('trace-uia-selftest-' + [Guid]::NewGuid().ToString('N')))
    [void][IO.Directory]::CreateDirectory($root)
    $script:SelfPassed = 0
    $script:SelfFailed = 0
    $script:SelfFailures = New-Object System.Collections.ArrayList

    function Add-SelfResult {
        param([bool]$Condition, [string]$Name)
        if ($Condition) {
            $script:SelfPassed++
            Write-Host "[PASS] $Name"
        } else {
            $script:SelfFailed++
            [void]$script:SelfFailures.Add($Name)
            Write-Host "[FAIL] $Name"
        }
    }

    try {
        $v03 = New-SelV03Doc
        $v02 = New-SelV02Doc

        $valid03 = @(Test-SessionObject $v03 '0.3')
        Add-SelfResult ($valid03.Count -eq 0) 'positivo: v0.3 capturado, editable, contrasena y todos los estados degradados'
        if ($valid03.Count -gt 0) { Write-Host ("  detalles: " + ($valid03 -join ' | ')) }
        $valid02 = @(Test-SessionObject $v02 '0.2')
        Add-SelfResult ($valid02.Count -eq 0) 'positivo: v0.2 sin UIA ni campos v0.3'
        if ($valid02.Count -gt 0) { Write-Host ("  detalles: " + ($valid02 -join ' | ')) }

        $bundle03 = Write-SelBundle $root 'positive-v03' $v03
        $bundleErrors = @(Test-Bundle $bundle03 '0.3' @('ClaveFicticia-007'))
        Add-SelfResult ($bundleErrors.Count -eq 0) 'positivo: bundle v0.3 completo con PNG, SHA-256 y Markdown'
        if ($bundleErrors.Count -gt 0) { Write-Host ("  detalles: " + ($bundleErrors -join ' | ')) }
        $bundle02 = Write-SelBundle $root 'positive-v02' $v02
        $bundleErrors02 = @(Test-Bundle $bundle02 '0.2')
        Add-SelfResult ($bundleErrors02.Count -eq 0) 'positivo: bundle v0.2 completo sin marcadores UIA'
        if ($bundleErrors02.Count -gt 0) { Write-Host ("  detalles: " + ($bundleErrors02 -join ' | ')) }

        function Test-InvalidDoc {
            param([string]$Name, $MutatedDoc, [string]$Expected = '0.3')
            $errs = @(Test-SessionObject $MutatedDoc $Expected)
            Add-SelfResult ($errs.Count -gt 0) ("negativo: " + $Name)
        }
        function Test-InvalidBundle {
            param([string]$Name, $CaseName, $MutatedDoc, [string]$Expected = '0.3', [string[]]$Forbidden = @())
            $bundle = Write-SelBundle $root $CaseName $MutatedDoc
            $errs = @(Test-Bundle $bundle $Expected $Forbidden)
            Add-SelfResult ($errs.Count -gt 0) ("negativo bundle: " + $Name)
        }

        $d = Copy-Doc $v03; $d.contract_version = '0.4'
        Test-InvalidDoc 'version 0.4 rechazada' $d
        Test-InvalidDoc 'v0.3 rechazada cuando se espera 0.2' $v03 '0.2'
        $d = Copy-Doc $v03; $d | Add-Member -NotePropertyName campo_desconocido -NotePropertyValue $true
        Test-InvalidDoc 'campo desconocido en raiz' $d
        $d = Copy-Doc $v03; $d.uia_policy.opt_in = $false
        Test-InvalidDoc 'uia_policy.opt_in false' $d
        $d = Copy-Doc $v03; $d.uia_policy.collects_values = $true
        Test-InvalidDoc 'uia_policy.collects_values true' $d
        $d = Copy-Doc $v03; $d.uia_policy.collects_keyboard = $true
        Test-InvalidDoc 'uia_policy.collects_keyboard true' $d
        $d = Copy-Doc $v03; $d.uia_policy.excludes_passwords = $false
        Test-InvalidDoc 'uia_policy.excludes_passwords false' $d
        $d = Copy-Doc $v03; $d.uia_policy.target_scope = 'all_windows'
        Test-InvalidDoc 'uia_policy.target_scope amplio' $d
        $d = Copy-Doc $v03; $d.uia_policy.PSObject.Properties.Remove('opt_in')
        Test-InvalidDoc 'uia_policy sin opt_in' $d
        $d = Copy-Doc $v03; $d.PSObject.Properties.Remove('uia_policy')
        Test-InvalidDoc 'v0.3 sin uia_policy' $d
        $d = Copy-Doc $v03; $d.interaction_policy.collects_text = $true
        Test-InvalidDoc 'interaction_policy.collects_text true' $d
        $d = Copy-Doc $v03; $d.capture_policy.redact_secrets = $false
        Test-InvalidDoc 'capture_policy.redact_secrets false' $d
        $d = Copy-Doc $v03; $d.events[3].event | Add-Member -NotePropertyName campo_desconocido -NotePropertyValue 1
        Test-InvalidDoc 'campo desconocido en observacion' $d
        $d = Copy-Doc $v03; $d.events[3].event.control | Add-Member -NotePropertyName value -NotePropertyValue 'texto sintetico'
        Test-InvalidDoc 'control con value' $d
        $d = Copy-Doc $v03; $d | Add-Member -NotePropertyName screen_x -NotePropertyValue 10
        Test-InvalidDoc 'clave absoluta screen_x' $d
        $d = Copy-Doc $v03; $d.events[6].event.control | Add-Member -NotePropertyName name -NotePropertyValue 'Campo filtrado'
        Test-InvalidDoc 'nombre en campo editable' $d
        $d = Copy-Doc $v03; $d.events[8].event.control | Add-Member -NotePropertyName name -NotePropertyValue 'Clave ficticia'
        Test-InvalidDoc 'nombre en campo de contrasena' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.name = 'password=valor-ficticio-007'
        Test-InvalidDoc 'nombre sensible en boton' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.automation_id = 'token=valor-ficticio-008'
        Test-InvalidDoc 'automation_id sensible' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.control_type = 'PasswordBox'
        Test-InvalidDoc 'tipo de control no admitido' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.rect.width = 0
        Test-InvalidDoc 'rectangulo de ancho cero' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.rect.x = 1
        Test-InvalidDoc 'rectangulo fuera del objetivo del clic' $d
        $d = Copy-Doc $v03; $d.events[3].event.PSObject.Properties.Remove('control')
        Test-InvalidDoc 'observacion capturada sin control' $d
        foreach ($degradedStatus in @('timeout', 'unsupported', 'target_changed', 'provider_error', 'queue_full', 'stopped')) {
            $d = Copy-Doc $v03
            $targetObservation = $null
            foreach ($candidate in $d.events) {
                if ($candidate.event.type -eq 'uia_observation' -and $candidate.event.status -eq $degradedStatus) {
                    $targetObservation = $candidate
                    break
                }
            }
            if ($null -ne $targetObservation) {
                $targetObservation.event | Add-Member -NotePropertyName control -NotePropertyValue (New-SelButtonControl)
            }
            Test-InvalidDoc "observacion degradada $degradedStatus con control" $d
        }
        $d = Copy-Doc $v03; $d.events[2].event.PSObject.Properties.Remove('uia_observation_id')
        Test-InvalidDoc 'clic v0.3 sin uia_observation_id' $d
        $d = Copy-Doc $v03; $d.events[2].event.uia_observation_id = 'evt_0007'
        Test-InvalidDoc 'clic con referencia UIA cruzada' $d
        $d = Copy-Doc $v03; $d.events[3].event.click_event_id = 'evt_0001'
        Test-InvalidDoc 'observacion referencia evento no clic' $d
        $d = Copy-Doc $v03; $d.events[3].event.click_event_id = 'evt_9999'
        Test-InvalidDoc 'observacion referencia clic inexistente' $d
        $d = Copy-Doc $v03; $d.events[3].at_ms = 50
        Test-InvalidDoc 'observacion anterior al clic' $d
        $d = Copy-Doc $v03; $d.events[3].event.status = 'ok'
        Test-InvalidDoc 'estado UIA desconocido' $d
        $d = Copy-Doc $v03; $d.events[3].event.control | Add-Member -NotePropertyName name_omitted -NotePropertyValue 'sensitive_text'
        Test-InvalidDoc 'nombre y name_omitted simultaneos' $d
        $d = Copy-Doc $v03; $d.events[6].event.control.name_omitted = 'otro'
        Test-InvalidDoc 'name_omitted no valido' $d
        $d = Copy-Doc $v03; $d.events[4].event_id = 'evt_0001'
        Test-InvalidDoc 'event_id duplicado' $d
        $d = Copy-Doc $v03; $d.events[3].at_ms = 50
        Test-InvalidDoc 'eventos fuera de orden' $d
        $d = Copy-Doc $v03; $d.events[2].event.x = 1
        Test-InvalidDoc 'clic fuera de coordenadas relativas' $d
        $d = Copy-Doc $v03; $d.events[0].event.type = 'key'
        Test-InvalidDoc 'tipo de evento desconocido' $d
        $d = Copy-Doc $v03; $d.events[2].event.after_capture.PSObject.Properties.Remove('screenshot_id')
        Test-InvalidDoc 'captura vinculada sin screenshot_id' $d
        $d = Copy-Doc $v03; $d.events[5].event.after_capture | Add-Member -NotePropertyName screenshot_id -NotePropertyValue 'captura-02'
        Test-InvalidDoc 'captura no vinculada con screenshot_id' $d
        $d = Copy-Doc $v03; $d.screenshots[1].path = 'screenshots/../02-tras-clic.png'
        Test-InvalidDoc 'ruta PNG con traversal' $d
        $d = Copy-Doc $v03; $d.title = "Linea 1`nLinea 2"
        Test-InvalidDoc 'titulo multilinea' $d
        $d = Copy-Doc $v03; $d.captured_at = '2026-13-40T99:99:99Z'
        Test-InvalidDoc 'timestamp invalido' $d
        $d = Copy-Doc $v03; $d.session_id = 'no-es-trace'
        Test-InvalidDoc 'session_id fuera de formato TRACE' $d
        $d = Copy-Doc $v03; $d.events = @()
        Test-InvalidDoc 'linea temporal vacia' $d
        $d = Copy-Doc $v03; $d.events[3].event.control.state | Add-Member -NotePropertyName campo -NotePropertyValue $true
        Test-InvalidDoc 'estado de control con campo desconocido' $d
        $d = Copy-Doc $v03
        $extraObs = [pscustomobject]@{ event_id = 'evt_0099'; at_ms = 160; event = [pscustomobject]@{ type = 'uia_observation'; click_event_id = 'evt_0003'; status = 'timeout' } }
        $d.events = @($d.events[0..3]) + @($extraObs) + @($d.events[4..($d.events.Count - 1)])
        Test-InvalidDoc 'dos observaciones para el mismo clic' $d

        $d = Copy-Doc $v02; $d | Add-Member -NotePropertyName uia_policy -NotePropertyValue (Copy-Doc $v03).uia_policy
        Test-InvalidDoc 'v0.2 con uia_policy' $d '0.2'
        $d = Copy-Doc $v02; $d.events[0] | Add-Member -NotePropertyName event_id -NotePropertyValue 'evt_0001'
        Test-InvalidDoc 'v0.2 con event_id' $d '0.2'
        $d = Copy-Doc $v02; $d.events[2].event | Add-Member -NotePropertyName uia_observation_id -NotePropertyValue 'evt_0004'
        Test-InvalidDoc 'v0.2 con uia_observation_id' $d '0.2'
        $d = Copy-Doc $v02; $d.events[0].event = [pscustomobject]@{ type = 'uia_observation'; click_event_id = 'evt_0001'; status = 'timeout' }
        Test-InvalidDoc 'v0.2 con evento uia_observation' $d '0.2'

        $d = Copy-Doc $v03; $d.title = 'Titulo con ClaveFicticia-007 sintetica'
        Test-InvalidBundle 'cadena ficticia prohibida en JSON' 'negative-forbidden-json' $d '0.3' @('ClaveFicticia-007')

        $d = Copy-Doc $v03; $d.screenshots[1].sha256 = ('0' * 64)
        Test-InvalidBundle 'SHA-256 de PNG no coincide' 'negative-sha' $d
        $d = Copy-Doc $v03; $d.screenshots[1].width = 2; $d.screenshots[1].height = 1
        Test-InvalidBundle 'dimensiones de PNG no coinciden' 'negative-dimensions' $d
        $folderBundle = Write-SelBundle $root 'negative-folder-id' (Copy-Doc $v03)
        $d = Copy-Doc $v03; $d.session_id = 'TRACE-20261228-120001'
        [IO.File]::WriteAllText(
            [IO.Path]::Combine($folderBundle, 'session.json'),
            (ConvertTo-Pretty2Json $d),
            (New-Object Text.UTF8Encoding($false))
        )
        $folderErrors = @(Test-Bundle $folderBundle '0.3')
        Add-SelfResult ($folderErrors.Count -gt 0) 'negativo bundle: nombre de carpeta no coincide con session_id'
        $d = Copy-Doc $v03; $d.events[0].event.label = 'Etiqueta con ClaveFicticia-007'
        Test-InvalidBundle 'cadena ficticia prohibida en sesion' 'negative-forbidden-inline' $d '0.3' @('ClaveFicticia-007')

        $mdBundle = Write-SelBundle $root 'negative-md-forbidden' (Copy-Doc $v03)
        [IO.File]::AppendAllText([IO.Path]::Combine($mdBundle, 'session.md'), "ClaveFicticia-007`n", (New-Object Text.UTF8Encoding($false)))
        $mdErrors = @(Test-Bundle $mdBundle '0.3' @('ClaveFicticia-007'))
        Add-SelfResult ($mdErrors.Count -gt 0) 'negativo bundle: cadena ficticia prohibida en Markdown'

        $missingMd = Write-SelBundle $root 'negative-missing-md' (Copy-Doc $v03)
        [IO.File]::Delete([IO.Path]::Combine($missingMd, 'session.md'))
        $missingMdErrors = @(Test-Bundle $missingMd '0.3')
        Add-SelfResult ($missingMdErrors.Count -gt 0) 'negativo bundle: falta session.md'

        $extraFile = Write-SelBundle $root 'negative-extra-file' (Copy-Doc $v03)
        [IO.File]::WriteAllText([IO.Path]::Combine($extraFile, 'extra.txt'), 'sintetico')
        $extraErrors = @(Test-Bundle $extraFile '0.3')
        Add-SelfResult ($extraErrors.Count -gt 0) 'negativo bundle: archivo extra no permitido'

        $missingPng = Write-SelBundle $root 'negative-missing-png' (Copy-Doc $v03)
        [IO.File]::Delete([IO.Path]::Combine($missingPng, 'screenshots\02-tras-clic.png'))
        $missingPngErrors = @(Test-Bundle $missingPng '0.3')
        Add-SelfResult ($missingPngErrors.Count -gt 0) 'negativo bundle: PNG referenciado ausente'

        Write-Host ''
        Write-Host ("[RESULT] validador UIA: {0} superadas, {1} fallidas" -f $script:SelfPassed, $script:SelfFailed)
        if ($script:SelfFailed -gt 0) {
            foreach ($failure in $script:SelfFailures) { Write-Host ("  fallo: " + $failure) }
            return 1
        }
        return 0
    } finally {
        if (Test-Path -LiteralPath $root) {
            Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

if ($SelfTest) {
    $result = Invoke-SelfTest
    exit $result
}

if ([string]::IsNullOrWhiteSpace($BundlePath)) {
    Write-Error 'Indica -BundlePath o usa -SelfTest.'
    exit 2
}
if (-not (Test-Path -LiteralPath $BundlePath -PathType Container)) {
    Write-Output "[FAIL] bundle inexistente: $BundlePath"
    exit 1
}
$errors = @(Test-Bundle $BundlePath $ExpectedContract $ForbiddenStrings)
if ($errors.Count -gt 0) {
    Write-Output ("[FAIL] validacion de bundle: " + $errors.Count + " errores")
    foreach ($message in $errors) { Write-Output ("  - " + $message) }
    exit 1
}
Write-Output ("[PASS] bundle valido: $BundlePath")
exit 0
