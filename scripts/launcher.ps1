# Visual GUI launcher for victory-scarlett (Presets, Texture Quality & RAM/VRAM Trims).
param(
    [string]$Game = '',
    [switch]$HeadlessSmokeTest,
    [string]$ApplyPreset = '',
    [string]$SettingsPathOverride = '',
    [string]$PrefsPathOverride = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$playScript = Join-Path $PSScriptRoot 'play-scarlett.ps1'
$rememberedGameFile = Join-Path $root 'game-folder.txt'
$localApp = if ($env:LOCALAPPDATA) { $env:LOCALAPPDATA } else { [Environment]::GetFolderPath('LocalApplicationData') }
$settingsFile = if ($SettingsPathOverride) { $SettingsPathOverride } elseif ($HeadlessSmokeTest) { Join-Path $env:TEMP 'victory-smoke-settings.txt' } elseif ($env:VICTORY_SETTINGS_FILE) { $env:VICTORY_SETTINGS_FILE } else { Join-Path $localApp 'victory\victory-settings.txt' }
$prefsFile = if ($PrefsPathOverride) { $PrefsPathOverride } elseif ($HeadlessSmokeTest) { Join-Path $env:TEMP 'victory-smoke-prefs.txt' } else { Join-Path $localApp 'victory\launcher-prefs.txt' }
$cacheDir = Join-Path $localApp 'victory-scarlett\cache'
$dataDir = Join-Path $localApp 'victory-scarlett\data'
$logDir = Join-Path $root 'logs'

#region Preset definitions & config I/O (single source of truth)

$PresetOrder = @('balanced', 'low-ram', 'ultra-low', 'quality', 'series-x')

$Presets = [ordered]@{
    'balanced' = [ordered]@{
        Title       = 'Balanced Smooth'
        Badge       = 'Recommended'
        CardHint    = '540p DLSS + FG 2X'
        Impact      = 'Series S, RT Off, DLSS Performance (540p -> 1080p), FG 2X, Full Textures. Best default balance of smoothness and crisp visuals.'
        RamEstimate = 'Standard (~31-33 GB peak commit)'
        Values      = [ordered]@{
            VICTORY_CONSOLE                  = 'series-s'
            VICTORY_RAY_TRACING              = '0'
            VICTORY_DLSS_MODE                = 'performance'
            VICTORY_DLSS_SIZE                = 'dlss'
            VICTORY_DLSS_PRESET              = 'default'
            VICTORY_FRAMEGEN                 = '1'
            VICTORY_FRAMEGEN_X               = '2'
            VICTORY_TEXTURE_QUALITY          = 'full'
            VICTORY_TEXTURE_ROOM_PERCENT     = '90'
            VICTORY_TEXTURE_BUDGET_MB        = ''
            VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
            VICTORY_STAGING_REST_MS          = '250'
            VICTORY_STAGING_SPARE_BLOCKS     = ''
            VICTORY_SEND_SPARE_MB            = ''
            VICTORY_DSTORAGE_STAGING_MB      = '256'
            VICTORY_LIST_POOL_IDLE_S         = '10'
            VICTORY_MEMORY_CARD_MB           = ''
            VICTORY_INPLACE                  = '1'
            VICTORY_INPLACE_MB               = '4096'
            VICTORY_HEAP_PACK                = '1'
            VICTORY_KNOWN_WRITES             = '1'
            VICTORY_GPU_ONLY                 = '0'
            VICTORY_PROBE_RAYS               = '1'
            VICTORY_OVERLAY                  = '1'
        }
    }
    'low-ram' = [ordered]@{
        Title       = 'Low RAM & 8GB VRAM'
        Badge       = 'Memory Saver'
        CardHint    = 'High Tex (-1 mip)'
        Impact      = 'Skips 1 top mip on large world textures (>=256 px), caps VRAM at 85%, reuses staging buffers immediately (0 ms), and trims spare pools.'
        RamEstimate = 'Saves ~1.5-3.0 GB RAM + cuts 8 GB VRAM spill'
        Values      = [ordered]@{
            VICTORY_CONSOLE                  = 'series-s'
            VICTORY_RAY_TRACING              = '0'
            VICTORY_DLSS_MODE                = 'performance'
            VICTORY_DLSS_SIZE                = 'dlss'
            VICTORY_DLSS_PRESET              = 'default'
            VICTORY_FRAMEGEN                 = '1'
            VICTORY_FRAMEGEN_X               = '2'
            VICTORY_TEXTURE_QUALITY          = 'high'
            VICTORY_TEXTURE_ROOM_PERCENT     = '85'
            VICTORY_TEXTURE_BUDGET_MB        = ''
            VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
            VICTORY_STAGING_REST_MS          = '0'
            VICTORY_STAGING_SPARE_BLOCKS     = '4'
            VICTORY_SEND_SPARE_MB            = '128'
            VICTORY_DSTORAGE_STAGING_MB      = '128'
            VICTORY_LIST_POOL_IDLE_S         = '5'
            VICTORY_MEMORY_CARD_MB           = '2048'
            VICTORY_INPLACE                  = '1'
            VICTORY_INPLACE_MB               = '2048'
            VICTORY_HEAP_PACK                = '1'
            VICTORY_KNOWN_WRITES             = '1'
            VICTORY_GPU_ONLY                 = '0'
            VICTORY_PROBE_RAYS               = '1'
            VICTORY_OVERLAY                  = '1'
        }
    }
    'ultra-low' = [ordered]@{
        Title       = 'Ultra Low RAM'
        Badge       = 'Min Commit'
        CardHint    = 'Low Tex + 3GB Cap'
        Impact      = 'Aggressive memory profile for 16-24 GB RAM PCs: Low textures (-3 mips), 3 GB texture hard cap, FG Off, minimal pools, In-Place Off.'
        RamEstimate = 'Lowest commit footprint (trades crispness)'
        Values      = [ordered]@{
            VICTORY_CONSOLE                  = 'series-s'
            VICTORY_RAY_TRACING              = '0'
            VICTORY_DLSS_MODE                = 'performance'
            VICTORY_DLSS_SIZE                = 'dlss'
            VICTORY_DLSS_PRESET              = 'default'
            VICTORY_FRAMEGEN                 = '0'
            VICTORY_FRAMEGEN_X               = '2'
            VICTORY_TEXTURE_QUALITY          = 'low'
            VICTORY_TEXTURE_ROOM_PERCENT     = '80'
            VICTORY_TEXTURE_BUDGET_MB        = '3072'
            VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
            VICTORY_STAGING_REST_MS          = '0'
            VICTORY_STAGING_SPARE_BLOCKS     = '2'
            VICTORY_SEND_SPARE_MB            = '128'
            VICTORY_DSTORAGE_STAGING_MB      = '64'
            VICTORY_LIST_POOL_IDLE_S         = '3'
            VICTORY_MEMORY_CARD_MB           = '1024'
            VICTORY_INPLACE                  = '0'
            VICTORY_INPLACE_MB               = ''
            VICTORY_HEAP_PACK                = '1'
            VICTORY_KNOWN_WRITES             = '1'
            VICTORY_GPU_ONLY                 = '0'
            VICTORY_PROBE_RAYS               = '1'
            VICTORY_OVERLAY                  = '1'
        }
    }
    'quality' = [ordered]@{
        Title       = 'Visual Quality'
        Badge       = 'Sharp 720p'
        CardHint    = '720p DLSS Quality'
        Impact      = 'Prioritizes image sharpness: Series S native 720p input, DLSS Quality -> 1080p, FG 2X, Full textures, 92% VRAM limit.'
        RamEstimate = 'Standard-High RAM (~32-34 GB peak commit)'
        Values      = [ordered]@{
            VICTORY_CONSOLE                  = 'series-s'
            VICTORY_RAY_TRACING              = '0'
            VICTORY_DLSS_MODE                = 'quality'
            VICTORY_DLSS_SIZE                = 'game'
            VICTORY_DLSS_PRESET              = 'default'
            VICTORY_FRAMEGEN                 = '1'
            VICTORY_FRAMEGEN_X               = '2'
            VICTORY_TEXTURE_QUALITY          = 'full'
            VICTORY_TEXTURE_ROOM_PERCENT     = '92'
            VICTORY_TEXTURE_BUDGET_MB        = ''
            VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
            VICTORY_STAGING_REST_MS          = '250'
            VICTORY_STAGING_SPARE_BLOCKS     = ''
            VICTORY_SEND_SPARE_MB            = '256'
            VICTORY_DSTORAGE_STAGING_MB      = '256'
            VICTORY_LIST_POOL_IDLE_S         = '10'
            VICTORY_MEMORY_CARD_MB           = ''
            VICTORY_INPLACE                  = '1'
            VICTORY_INPLACE_MB               = '4096'
            VICTORY_HEAP_PACK                = '1'
            VICTORY_KNOWN_WRITES             = '1'
            VICTORY_GPU_ONLY                 = '0'
            VICTORY_PROBE_RAYS               = '1'
            VICTORY_OVERLAY                  = '1'
        }
    }
    'series-x' = [ordered]@{
        Title       = 'Series X High-End'
        Badge       = '16GB+ VRAM'
        CardHint    = 'Native Assets'
        Impact      = 'Higher fidelity Series X device profile with game-native upscaler (DLSS Off), Full textures, and 3072 MB render target reserve.'
        RamEstimate = 'High VRAM / 32 GB+ RAM recommended'
        Values      = [ordered]@{
            VICTORY_CONSOLE                  = 'series-x'
            VICTORY_RAY_TRACING              = '0'
            VICTORY_DLSS_MODE                = 'off'
            VICTORY_DLSS_SIZE                = 'game'
            VICTORY_DLSS_PRESET              = 'default'
            VICTORY_FRAMEGEN                 = '0'
            VICTORY_FRAMEGEN_X               = '2'
            VICTORY_TEXTURE_QUALITY          = 'full'
            VICTORY_TEXTURE_ROOM_PERCENT     = '92'
            VICTORY_TEXTURE_BUDGET_MB        = ''
            VICTORY_CARD_ROOM_FOR_TARGETS_MB = '3072'
            VICTORY_STAGING_REST_MS          = '250'
            VICTORY_STAGING_SPARE_BLOCKS     = ''
            VICTORY_SEND_SPARE_MB            = ''
            VICTORY_DSTORAGE_STAGING_MB      = '256'
            VICTORY_LIST_POOL_IDLE_S         = '10'
            VICTORY_MEMORY_CARD_MB           = ''
            VICTORY_INPLACE                  = '1'
            VICTORY_INPLACE_MB               = '4096'
            VICTORY_HEAP_PACK                = '1'
            VICTORY_KNOWN_WRITES             = '1'
            VICTORY_GPU_ONLY                 = '0'
            VICTORY_PROBE_RAYS               = '1'
            VICTORY_OVERLAY                  = '1'
        }
    }
}

$PlayDefaults = [ordered]@{
    VICTORY_CONSOLE                  = 'series-s'
    VICTORY_RAY_TRACING              = '0'
    VICTORY_DLSS_MODE                = 'off'
    VICTORY_DLSS_SIZE                = 'game'
    VICTORY_DLSS_PRESET              = 'default'
    VICTORY_FRAMEGEN                 = '0'
    VICTORY_FRAMEGEN_X               = '2'
    VICTORY_TEXTURE_QUALITY          = 'full'
    VICTORY_TEXTURE_ROOM_PERCENT     = '90'
    VICTORY_TEXTURE_BUDGET_MB        = ''
    VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
    VICTORY_STAGING_REST_MS          = '250'
    VICTORY_STAGING_SPARE_BLOCKS     = ''
    VICTORY_SEND_SPARE_MB            = ''
    VICTORY_DSTORAGE_STAGING_MB      = '256'
    VICTORY_LIST_POOL_IDLE_S         = '10'
    VICTORY_MEMORY_CARD_MB           = ''
    VICTORY_INPLACE                  = '1'
    VICTORY_INPLACE_MB               = '4096'
    VICTORY_HEAP_PACK                = '1'
    VICTORY_KNOWN_WRITES             = '1'
    VICTORY_GPU_ONLY                 = '0'
    VICTORY_PROBE_RAYS               = '1'
    VICTORY_OVERLAY                  = '0'
}

function Test-SafeLeaf([string]$Path) {
    if (-not $Path) { return $false }
    try { return [bool](Test-Path -LiteralPath $Path -PathType Leaf -ErrorAction Stop) } catch { return $false }
}

function Read-KeyValueFile([string]$Path, [string]$KeyPattern) {
    $map = [ordered]@{}
    if (Test-SafeLeaf $Path) {
        foreach ($line in Get-Content -LiteralPath $Path -ErrorAction SilentlyContinue) {
            if ($line -match "^\s*($KeyPattern)\s*=(.*)$") {
                $map[$Matches[1]] = $Matches[2].Trim()
            }
        }
    }
    return $map
}

function Write-VictorySettingsFile([string]$Path, [hashtable]$Updates) {
    $dir = Split-Path -Parent $Path
    if ($dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    $header = '# Saved by the settings menu (F1) or Scarlett Launcher. scripts\play-scarlett.ps1 applies these over its defaults.'
    $preserved = New-Object System.Collections.Generic.List[string]
    if (Test-SafeLeaf $Path) {
        foreach ($line in Get-Content -LiteralPath $Path -ErrorAction SilentlyContinue) {
            if ($line -match '^\s*(VICTORY_[A-Z0-9_]+)\s*=') {
                $k = $Matches[1]
                if ($Updates.Contains($k)) { continue }
            }
            $preserved.Add($line)
        }
    }
    if (($preserved | Where-Object { $_.Trim() -ne '' }).Count -eq 0) {
        $preserved.Clear()
        $preserved.Add($header)
    }
    foreach ($k in $Updates.Keys) {
        $v = [string]$Updates[$k]
        if ($v -ne '') {
            $preserved.Add("$k=$v")
        }
    }
    $tmp = "$Path.tmp"
    [System.IO.File]::WriteAllLines($tmp, $preserved, [System.Text.UTF8Encoding]::new($false))
    Move-Item -LiteralPath $tmp -Destination $Path -Force
}

function Write-SimplePrefsFile([string]$Path, [hashtable]$Prefs) {
    $dir = Split-Path -Parent $Path
    if ($dir) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    $lines = foreach ($k in $Prefs.Keys) { "$k=$($Prefs[$k])" }
    [System.IO.File]::WriteAllLines($Path, $lines, [System.Text.UTF8Encoding]::new($false))
}

function Resolve-InitialGameFolder([string]$CliGame) {
    if ($CliGame) {
        $g = $CliGame.Trim().Trim('"')
        if ((Test-SafeLeaf $g) -and $g.EndsWith('.exe')) { $g = Split-Path -Parent $g }
        return $g
    }
    if (Test-SafeLeaf $rememberedGameFile) {
        $saved = Get-Content -LiteralPath $rememberedGameFile -TotalCount 1 -ErrorAction SilentlyContinue
        if ($saved) { return $saved.Trim().Trim('"') }
    }
    return ''
}

function Build-PlayArgs([hashtable]$Cfg, [hashtable]$Prefs, [string]$GamePath, [switch]$DryRun, [switch]$OnlyPrecompile) {
    $argList = New-Object System.Collections.Generic.List[string]
    $argList.Add('-NoProfile')
    $argList.Add('-ExecutionPolicy')
    $argList.Add('Bypass')
    $argList.Add('-File')
    $argList.Add($playScript)
    if ($GamePath) {
        $argList.Add('-Game')
        $argList.Add($GamePath)
    }
    $build = if ($Prefs['LAUNCHER_BUILD'] -in 'diag', 'release') { $Prefs['LAUNCHER_BUILD'] } else { 'diag' }
    $argList.Add('-Build')
    $argList.Add($build)

    $console = if ($Cfg['VICTORY_CONSOLE'] -in 'series-s', 'series-x') { $Cfg['VICTORY_CONSOLE'] } else { 'series-s' }
    $argList.Add('-Console')
    $argList.Add($console)

    if ($Cfg['VICTORY_RAY_TRACING'] -eq '1') {
        $argList.Add('-RayTracing')
    } else {
        $argList.Add('-NoRayTracing')
    }

    $dlss = if ($Cfg['VICTORY_DLSS_MODE']) { $Cfg['VICTORY_DLSS_MODE'] } else { 'off' }
    $argList.Add('-DLSS')
    $argList.Add($dlss)

    if ($Cfg['VICTORY_FRAMEGEN'] -eq '1' -and $Cfg['VICTORY_RAY_TRACING'] -ne '1' -and $console -eq 'series-s') {
        $argList.Add('-FrameGen')
        if ($Cfg['VICTORY_FRAMEGEN_X'] -in '0', '2', '3', '4', '5', '6') {
            $argList.Add('-FrameGenX')
            $argList.Add($Cfg['VICTORY_FRAMEGEN_X'])
        }
    } else {
        $argList.Add('-NoFrameGen')
    }

    $texQ = if ($Cfg['VICTORY_TEXTURE_QUALITY'] -in 'full', 'high', 'medium', 'low') { $Cfg['VICTORY_TEXTURE_QUALITY'] } else { 'full' }
    $argList.Add('-TextureQuality')
    $argList.Add($texQ)

    if ($Cfg['VICTORY_GPU_ONLY'] -eq '1') {
        $argList.Add('-Hooks')
    } elseif ($Cfg['VICTORY_KNOWN_WRITES'] -eq '0') {
        $argList.Add('-NoHooks')
    } else {
        $argList.Add('-KnownWrites')
    }

    if ($Cfg['VICTORY_PROBE_RAYS'] -eq '0') {
        $argList.Add('-NoProbeRays')
    }
    if ($Prefs['LAUNCHER_AUTOSTART'] -eq '1') {
        $argList.Add('-AutoStart')
    }
    if ($Prefs['LAUNCHER_NOPRECOMPILE'] -eq '1' -and -not $OnlyPrecompile) {
        $argList.Add('-NoPrecompile')
    }
    if ($OnlyPrecompile) {
        $argList.Add('-OnlyPrecompile')
    }
    if ($DryRun) {
        $argList.Add('-DryRun')
    }
    return $argList.ToArray()
}

function Find-MatchingPreset([hashtable]$Cfg) {
    foreach ($name in $PresetOrder) {
        $pv = $Presets[$name].Values
        $same = $true
        foreach ($k in $pv.Keys) {
            $cur = if ($Cfg.Contains($k)) { [string]$Cfg[$k] } else { '' }
            if ($cur -ne [string]$pv[$k]) {
                $same = $false
                break
            }
        }
        if ($same) { return $name }
    }
    return 'custom'
}

function Load-CurrentConfig {
    $cfg = [ordered]@{}
    $hasFile = Test-SafeLeaf $settingsFile
    $seed = if ($hasFile) { $PlayDefaults } else { $Presets['balanced'].Values }
    foreach ($k in $seed.Keys) {
        $cfg[$k] = [string]$seed[$k]
    }
    if (-not $hasFile) {
        return $cfg
    }
    $fromFile = Read-KeyValueFile -Path $settingsFile -KeyPattern 'VICTORY_[A-Z0-9_]+'
    foreach ($k in $fromFile.Keys) {
        if ($cfg.Contains($k)) { $cfg[$k] = $fromFile[$k] }
    }
    return $cfg
}

#endregion

#region XAML UI (English, Dark-Styled ComboBoxes, 3-Tab UX)

Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase, System.Windows.Forms

[xml]$Xaml = @"
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="VIctory Scarlett Launcher"
        Width="980" Height="740" MinWidth="880" MinHeight="640"
        WindowStartupLocation="CenterScreen"
        Background="#0C111B" Foreground="#E6EDF7" FontFamily="Segoe UI">
    <Window.Resources>
        <Style TargetType="TextBlock">
            <Setter Property="Foreground" Value="#E2E9F4"/>
        </Style>
        <Style x:Key="Card" TargetType="Border">
            <Setter Property="Background" Value="#141C2B"/>
            <Setter Property="BorderBrush" Value="#25324A"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="CornerRadius" Value="10"/>
            <Setter Property="Padding" Value="14"/>
            <Setter Property="Margin" Value="0,0,0,12"/>
        </Style>
        <Style x:Key="SectionHeader" TargetType="TextBlock">
            <Setter Property="FontSize" Value="14"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Foreground" Value="#7CC0FF"/>
            <Setter Property="Margin" Value="0,0,0,10"/>
        </Style>
        <Style x:Key="FieldLabel" TargetType="TextBlock">
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="Foreground" Value="#B9C8DF"/>
            <Setter Property="VerticalAlignment" Value="Center"/>
        </Style>
        <Style x:Key="Hint" TargetType="TextBlock">
            <Setter Property="FontSize" Value="11"/>
            <Setter Property="Foreground" Value="#7C90AD"/>
            <Setter Property="TextWrapping" Value="Wrap"/>
            <Setter Property="Margin" Value="0,3,0,8"/>
        </Style>
        <Style TargetType="TextBox">
            <Setter Property="Background" Value="#0E1420"/>
            <Setter Property="Foreground" Value="#E6EDF7"/>
            <Setter Property="CaretBrush" Value="#7CC0FF"/>
            <Setter Property="BorderBrush" Value="#2E3E5B"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Height" Value="30"/>
            <Setter Property="Padding" Value="9,5"/>
            <Setter Property="VerticalContentAlignment" Value="Center"/>
        </Style>
        <Style TargetType="CheckBox">
            <Setter Property="Foreground" Value="#DCE5F2"/>
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="Margin" Value="0,5,0,5"/>
            <Setter Property="VerticalContentAlignment" Value="Center"/>
            <Setter Property="Cursor" Value="Hand"/>
        </Style>

        <!-- Clean Dark ComboBox Template -->
        <Style TargetType="ComboBoxItem">
            <Setter Property="Background" Value="#182234"/>
            <Setter Property="Foreground" Value="#E6EDF7"/>
            <Setter Property="Padding" Value="10,7"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="ComboBoxItem">
                        <Border x:Name="Bd" Background="{TemplateBinding Background}" Padding="{TemplateBinding Padding}">
                            <ContentPresenter VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#25344E"/>
                            </Trigger>
                            <Trigger Property="IsSelected" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#1F5FAD"/>
                                <Setter Property="Foreground" Value="#FFFFFF"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
        <Style TargetType="ComboBox">
            <Setter Property="Foreground" Value="#E6EDF7"/>
            <Setter Property="Background" Value="#1A2436"/>
            <Setter Property="BorderBrush" Value="#314260"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Height" Value="30"/>
            <Setter Property="Padding" Value="10,0,28,0"/>
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="SnapsToDevicePixels" Value="True"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="ComboBox">
                        <Grid>
                            <ToggleButton x:Name="ToggleButton"
                                          Focusable="False"
                                          IsChecked="{Binding IsDropDownOpen, Mode=TwoWay, RelativeSource={RelativeSource TemplatedParent}}"
                                          ClickMode="Press">
                                <ToggleButton.Template>
                                    <ControlTemplate TargetType="ToggleButton">
                                        <Border x:Name="Border"
                                                Background="#1A2436"
                                                BorderBrush="#314260"
                                                BorderThickness="1"
                                                CornerRadius="6">
                                            <Grid>
                                                <Grid.ColumnDefinitions>
                                                    <ColumnDefinition Width="*"/>
                                                    <ColumnDefinition Width="26"/>
                                                </Grid.ColumnDefinitions>
                                                <Path Grid.Column="1" HorizontalAlignment="Center" VerticalAlignment="Center"
                                                      Data="M 0 0 L 4 4 L 8 0 Z" Fill="#94A8C7"/>
                                            </Grid>
                                        </Border>
                                        <ControlTemplate.Triggers>
                                            <Trigger Property="IsMouseOver" Value="True">
                                                <Setter TargetName="Border" Property="Background" Value="#212E45"/>
                                                <Setter TargetName="Border" Property="BorderBrush" Value="#4E73AD"/>
                                            </Trigger>
                                            <Trigger Property="IsEnabled" Value="False">
                                                <Setter TargetName="Border" Property="Opacity" Value="0.45"/>
                                            </Trigger>
                                        </ControlTemplate.Triggers>
                                    </ControlTemplate>
                                </ToggleButton.Template>
                            </ToggleButton>
                            <ContentPresenter x:Name="ContentSite"
                                              IsHitTestVisible="False"
                                              Content="{TemplateBinding SelectionBoxItem}"
                                              ContentTemplate="{TemplateBinding SelectionBoxItemTemplate}"
                                              Margin="10,0,28,0"
                                              VerticalAlignment="Center"
                                              HorizontalAlignment="Left"/>
                            <Popup x:Name="Popup"
                                   Placement="Bottom"
                                   IsOpen="{TemplateBinding IsDropDownOpen}"
                                   AllowsTransparency="True"
                                   Focusable="False"
                                   PopupAnimation="Fade">
                                <Grid MinWidth="{TemplateBinding ActualWidth}" MaxHeight="{TemplateBinding MaxDropDownHeight}">
                                    <Border Background="#182234" BorderBrush="#3B5175" BorderThickness="1" CornerRadius="6" Margin="0,2,0,0">
                                        <ScrollViewer Margin="2" SnapsToDevicePixels="True">
                                            <StackPanel IsItemsHost="True" KeyboardNavigation.DirectionalNavigation="Contained"/>
                                        </ScrollViewer>
                                    </Border>
                                </Grid>
                            </Popup>
                        </Grid>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsEnabled" Value="False">
                                <Setter Property="Opacity" Value="0.5"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <!-- Clean Pill & Action Buttons -->
        <Style x:Key="ActionBtn" TargetType="Button">
            <Setter Property="Background" Value="#1C2638"/>
            <Setter Property="Foreground" Value="#E6EDF7"/>
            <Setter Property="BorderBrush" Value="#314260"/>
            <Setter Property="BorderThickness" Value="1"/>
            <Setter Property="Padding" Value="14,7"/>
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}"
                                BorderThickness="{TemplateBinding BorderThickness}" CornerRadius="6" Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#26354E"/>
                                <Setter TargetName="Bd" Property="BorderBrush" Value="#4F74B0"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#162030"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="PresetBtn" TargetType="Button">
            <Setter Property="Background" Value="#182133"/>
            <Setter Property="BorderBrush" Value="#2B3A54"/>
            <Setter Property="BorderThickness" Value="1.5"/>
            <Setter Property="Padding" Value="10,9"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}"
                                BorderThickness="{TemplateBinding BorderThickness}" CornerRadius="8" Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Stretch" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#202D46"/>
                                <Setter TargetName="Bd" Property="BorderBrush" Value="#4F79BA"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="PlayBtn" TargetType="Button">
            <Setter Property="Background" Value="#1F7AE0"/>
            <Setter Property="Foreground" Value="#FFFFFF"/>
            <Setter Property="Padding" Value="26,11"/>
            <Setter Property="FontSize" Value="14"/>
            <Setter Property="FontWeight" Value="Bold"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd" Background="{TemplateBinding Background}" CornerRadius="8" Padding="{TemplateBinding Padding}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#2D8CF5"/>
                            </Trigger>
                            <Trigger Property="IsPressed" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#1860B3"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <!-- Modern TabControl -->
        <Style TargetType="TabControl">
            <Setter Property="Background" Value="Transparent"/>
            <Setter Property="BorderThickness" Value="0"/>
        </Style>
        <Style TargetType="TabItem">
            <Setter Property="Foreground" Value="#8DA2C0"/>
            <Setter Property="FontSize" Value="12"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Padding" Value="16,8"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="TabItem">
                        <Border x:Name="Bd" Background="#141C2B" BorderBrush="#25324A" BorderThickness="1" CornerRadius="7" Margin="0,0,8,10" Padding="{TemplateBinding Padding}">
                            <ContentPresenter ContentSource="Header" HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#1C273D"/>
                                <Setter Property="Foreground" Value="#E6EDF7"/>
                            </Trigger>
                            <Trigger Property="IsSelected" Value="True">
                                <Setter TargetName="Bd" Property="Background" Value="#1E3960"/>
                                <Setter TargetName="Bd" Property="BorderBrush" Value="#3B82F6"/>
                                <Setter Property="Foreground" Value="#FFFFFF"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
    </Window.Resources>

    <Grid Margin="16">
        <Grid.RowDefinitions>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="Auto"/>
            <RowDefinition Height="*"/>
            <RowDefinition Height="Auto"/>
        </Grid.RowDefinitions>

        <!-- Header -->
        <Border Grid.Row="0" Style="{StaticResource Card}" Padding="16,12">
            <Grid>
                <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                </Grid.ColumnDefinitions>
                <StackPanel Grid.Column="0">
                    <StackPanel Orientation="Horizontal">
                        <TextBlock Text="VICTORY SCARLETT LAUNCHER" FontSize="19" FontWeight="Bold" Foreground="#FFFFFF"/>
                        <Border x:Name="PillPreset" Background="#1E3960" BorderBrush="#3B82F6" BorderThickness="1" CornerRadius="5" Padding="9,2" Margin="12,1,0,1" VerticalAlignment="Center">
                            <TextBlock x:Name="TxtPresetBadge" Text="CUSTOM" FontSize="11" FontWeight="SemiBold" Foreground="#8BC8FF"/>
                        </Border>
                    </StackPanel>
                    <TextBlock x:Name="TxtHardwareInfo" Text="Detecting GPU &amp; system memory..." FontSize="12" Foreground="#97ABC7" Margin="0,4,0,0"/>
                    <TextBlock x:Name="TxtStatusLine" Text="Ready" FontSize="11" Foreground="#6ED39D" Margin="0,3,0,0"/>
                </StackPanel>
                <StackPanel Grid.Column="1" VerticalAlignment="Center" HorizontalAlignment="Right">
                    <TextBlock x:Name="TxtDlssStatus" Text="DLSS SDK: checking..." FontSize="11" HorizontalAlignment="Right" Foreground="#97ABC7"/>
                    <TextBlock x:Name="TxtBuildStatus" Text="Binary: checking..." FontSize="11" HorizontalAlignment="Right" Foreground="#97ABC7" Margin="0,4,0,0"/>
                </StackPanel>
            </Grid>
        </Border>

        <!-- First-Time Setup Alert Bar (collapses automatically once ready) -->
        <Border x:Name="SetupAlertBar" Grid.Row="1" Background="#251F14" BorderBrush="#D99B38" BorderThickness="1" CornerRadius="8" Padding="14,9" Margin="0,0,0,10" Visibility="Collapsed">
            <Grid>
                <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                </Grid.ColumnDefinitions>
                <StackPanel Grid.Column="0" VerticalAlignment="Center" Margin="0,0,10,0">
                    <TextBlock x:Name="TxtSetupAlertTitle" Text="First-Time Setup Required" FontSize="12" FontWeight="SemiBold" Foreground="#F6C177"/>
                    <TextBlock x:Name="TxtSetupAlertDetail" Text="Complete the highlighted setup steps before playing." FontSize="11" Foreground="#E7D3B0" TextWrapping="Wrap" Margin="0,2,0,0"/>
                </StackPanel>
                <WrapPanel Grid.Column="1" VerticalAlignment="Center">
                    <Button x:Name="BtnBannerGame" Content="1. Select Game Folder" Style="{StaticResource ActionBtn}" Padding="10,5" FontSize="11" Margin="0,0,6,0" Visibility="Collapsed"/>
                    <Button x:Name="BtnBannerSdk" Content="2. Install DLSS SDK (~70 MB)" Style="{StaticResource ActionBtn}" Padding="10,5" FontSize="11" Margin="0,0,6,0" Visibility="Collapsed"/>
                    <Button x:Name="BtnBannerUseFsr" Content="Use FSR Instead" Style="{StaticResource ActionBtn}" Padding="10,5" FontSize="11" Margin="0,0,6,0" Visibility="Collapsed"/>
                    <Button x:Name="BtnBannerBuild" Content="3. Build Binary" Style="{StaticResource ActionBtn}" Padding="10,5" FontSize="11" Margin="0,0,6,0" Visibility="Collapsed"/>
                    <Button x:Name="BtnBannerGuide" Content="Open Setup Guide" Style="{StaticResource ActionBtn}" Padding="10,5" FontSize="11"/>
                </WrapPanel>
            </Grid>
        </Border>

        <!-- Presets Bar -->
        <Border Grid.Row="2" Style="{StaticResource Card}" Padding="14,12">
            <StackPanel>
                <Grid Margin="0,0,0,8">
                    <TextBlock Text="One-Click Presets" FontSize="13" FontWeight="SemiBold" Foreground="#7CC0FF" HorizontalAlignment="Left"/>
                    <TextBlock x:Name="TxtRamEstimate" Text="Memory profile: -" FontSize="11" Foreground="#6ED39D" HorizontalAlignment="Right"/>
                </Grid>

                <UniformGrid Columns="5" Margin="0,0,0,8">
                    <Button x:Name="BtnPresetBalanced" Style="{StaticResource PresetBtn}" Margin="0,0,7,0">
                        <StackPanel>
                            <TextBlock Text="Balanced Smooth" FontWeight="SemiBold" FontSize="12" HorizontalAlignment="Center"/>
                            <TextBlock Text="540p DLSS + FG 2X" FontSize="10" Foreground="#8FA6C7" HorizontalAlignment="Center" Margin="0,2,0,0"/>
                        </StackPanel>
                    </Button>
                    <Button x:Name="BtnPresetLowRam" Style="{StaticResource PresetBtn}" Margin="0,0,7,0">
                        <StackPanel>
                            <TextBlock Text="Low RAM &amp; 8GB VRAM" FontWeight="SemiBold" FontSize="12" HorizontalAlignment="Center"/>
                            <TextBlock Text="High Tex (-1 mip)" FontSize="10" Foreground="#6ED39D" HorizontalAlignment="Center" Margin="0,2,0,0"/>
                        </StackPanel>
                    </Button>
                    <Button x:Name="BtnPresetUltraLow" Style="{StaticResource PresetBtn}" Margin="0,0,7,0">
                        <StackPanel>
                            <TextBlock Text="Ultra Low RAM" FontWeight="SemiBold" FontSize="12" HorizontalAlignment="Center"/>
                            <TextBlock Text="Low Tex + 3 GB Cap" FontSize="10" Foreground="#F6C177" HorizontalAlignment="Center" Margin="0,2,0,0"/>
                        </StackPanel>
                    </Button>
                    <Button x:Name="BtnPresetQuality" Style="{StaticResource PresetBtn}" Margin="0,0,7,0">
                        <StackPanel>
                            <TextBlock Text="Visual Quality" FontWeight="SemiBold" FontSize="12" HorizontalAlignment="Center"/>
                            <TextBlock Text="720p DLSS Quality" FontSize="10" Foreground="#8FA6C7" HorizontalAlignment="Center" Margin="0,2,0,0"/>
                        </StackPanel>
                    </Button>
                    <Button x:Name="BtnPresetSeriesX" Style="{StaticResource PresetBtn}">
                        <StackPanel>
                            <TextBlock Text="Series X High-End" FontWeight="SemiBold" FontSize="12" HorizontalAlignment="Center"/>
                            <TextBlock Text="Native 16GB+ VRAM" FontSize="10" Foreground="#8FA6C7" HorizontalAlignment="Center" Margin="0,2,0,0"/>
                        </StackPanel>
                    </Button>
                </UniformGrid>

                <TextBlock x:Name="TxtPresetDesc" Text="Select a preset above or customize settings in the tabs below." FontSize="11" Foreground="#9FB3CF" TextWrapping="Wrap"/>
            </StackPanel>
        </Border>

        <!-- Clean 4-Tab Settings & Setup Area -->
        <TabControl x:Name="MainTabs" Grid.Row="3" Margin="0,0,0,8">
            <!-- TAB 1: Quick Setup -->
            <TabItem x:Name="TabQuickSetup" Header="Quick Setup">
                <ScrollViewer VerticalScrollBarVisibility="Auto">
                    <Grid>
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width="*"/>
                            <ColumnDefinition Width="12"/>
                            <ColumnDefinition Width="*"/>
                        </Grid.ColumnDefinitions>

                        <!-- Left: Display & Upscaling -->
                        <Border Grid.Column="0" Style="{StaticResource Card}" Margin="0">
                            <StackPanel>
                                <TextBlock Text="Display &amp; Upscaling" Style="{StaticResource SectionHeader}"/>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Console Profile" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbConsole">
                                        <ComboBoxItem Tag="series-s" Content="Series S (Smooth + DLSS/FG Supported)"/>
                                        <ComboBoxItem Tag="series-x" Content="Series X (Higher Assets, Native FSR)"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Ray Tracing" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbRayTracing">
                                        <ComboBoxItem Tag="0" Content="Off (Recommended for playable FPS)"/>
                                        <ComboBoxItem Tag="1" Content="On (Experimental / Very Slow)"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="DLSS Mode" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbDlssMode">
                                        <ComboBoxItem Tag="off" Content="Off (Game Built-in FSR)"/>
                                        <ComboBoxItem Tag="dlaa" Content="DLAA (Native Anti-Aliasing)"/>
                                        <ComboBoxItem Tag="quality" Content="Quality"/>
                                        <ComboBoxItem Tag="balanced" Content="Balanced"/>
                                        <ComboBoxItem Tag="performance" Content="Performance (Recommended)"/>
                                        <ComboBoxItem Tag="ultraperformance" Content="Ultra Performance (clamped to 540p)"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Series S Render Size" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbDlssSize">
                                        <ComboBoxItem Tag="dlss" Content="From DLSS Mode (540p / 626p -> 1080p)"/>
                                        <ComboBoxItem Tag="game" Content="Game Default (720p)"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="DLSS Model Preset" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbDlssPreset">
                                        <ComboBoxItem Tag="default" Content="Default"/>
                                        <ComboBoxItem Tag="k" Content="Preset K (Transformer)"/>
                                        <ComboBoxItem Tag="j" Content="Preset J"/>
                                        <ComboBoxItem Tag="m" Content="Preset M"/>
                                        <ComboBoxItem Tag="l" Content="Preset L"/>
                                        <ComboBoxItem Tag="e" Content="Preset E"/>
                                        <ComboBoxItem Tag="f" Content="Preset F"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="DLSS Frame Generation" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbFrameGen">
                                        <ComboBoxItem Tag="1" Content="On"/>
                                        <ComboBoxItem Tag="0" Content="Off"/>
                                    </ComboBox>
                                </Grid>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="155"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Frame Gen Multiplier" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbFrameGenX">
                                        <ComboBoxItem Tag="2" Content="2X (Recommended)"/>
                                        <ComboBoxItem Tag="3" Content="3X (RTX 50 Series)"/>
                                        <ComboBoxItem Tag="4" Content="4X (RTX 50 Series)"/>
                                        <ComboBoxItem Tag="5" Content="5X (RTX 50 Series)"/>
                                        <ComboBoxItem Tag="6" Content="6X (RTX 50 Series)"/>
                                        <ComboBoxItem Tag="0" Content="Paused (Toggle later in F1)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock x:Name="TxtDisplayGuardNote" Text="" Style="{StaticResource Hint}" Foreground="#F6C177" Visibility="Collapsed"/>
                            </StackPanel>
                        </Border>

                        <!-- Right: Texture Quality, Memory Summary & Everyday Toggles -->
                        <StackPanel Grid.Column="2">
                            <Border Style="{StaticResource Card}">
                                <StackPanel>
                                    <TextBlock Text="Texture Quality &amp; Visual Fixes" Style="{StaticResource SectionHeader}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="145"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Texture Quality" Style="{StaticResource FieldLabel}" FontWeight="SemiBold"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbTextureQuality">
                                            <ComboBoxItem Tag="full" Content="Full / Original (0 mips skipped)"/>
                                            <ComboBoxItem Tag="high" Content="High (-1 mip >=256 px, saves ~50-75%)"/>
                                            <ComboBoxItem Tag="medium" Content="Medium (-2 mips >=128 px)"/>
                                            <ComboBoxItem Tag="low" Content="Low (-3 mips >=128 px, minimum RAM)"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="Skips top mip levels on large world textures only. UI icons, fonts, and render targets remain full resolution with zero shader recompile." Style="{StaticResource Hint}"/>

                                    <CheckBox x:Name="ChkProbeRays" Content="Fix purple foliage glow when Ray Tracing is Off (Probe Rays = On)"/>
                                    <CheckBox x:Name="ChkHeapPack" Content="Pack Texture Heaps (reduces building pop-in and 64 MB holes)"/>
                                </StackPanel>
                            </Border>

                            <Border Style="{StaticResource Card}" Margin="0">
                                <StackPanel>
                                    <Grid Margin="0,0,0,6">
                                        <TextBlock Text="Quick Options &amp; Memory Summary" Style="{StaticResource SectionHeader}" Margin="0"/>
                                        <Button x:Name="BtnGoMemoryTab" Content="Tune RAM/VRAM ->" Style="{StaticResource ActionBtn}" Padding="10,4" FontSize="11" HorizontalAlignment="Right"/>
                                    </Grid>
                                    <TextBlock x:Name="TxtQuickMemSummary" Text="" Style="{StaticResource Hint}" Foreground="#9FB3CF" Margin="0,0,0,8"/>

                                    <CheckBox x:Name="ChkOverlay" Content="Show Performance Statistics Overlay (toggle in-game with Insert)"/>
                                    <CheckBox x:Name="ChkAutoStart" Content="Auto-Skip Start Screens (-AutoStart presses A / Enter automatically)"/>
                                    <CheckBox x:Name="ChkCloseOnLaunch" Content="Close launcher window automatically after starting game"/>
                                </StackPanel>
                            </Border>
                        </StackPanel>
                    </Grid>
                </ScrollViewer>
            </TabItem>

            <!-- TAB 2: Memory & Performance -->
            <TabItem x:Name="TabMemory" Header="Memory &amp; Performance">
                <ScrollViewer VerticalScrollBarVisibility="Auto">
                    <Grid>
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width="*"/>
                            <ColumnDefinition Width="12"/>
                            <ColumnDefinition Width="*"/>
                        </Grid.ColumnDefinitions>

                        <!-- Left: VRAM & Card Budgets -->
                        <StackPanel Grid.Column="0">
                            <Border Style="{StaticResource Card}">
                                <StackPanel>
                                    <TextBlock Text="VRAM &amp; Texture Budgets" Style="{StaticResource SectionHeader}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Texture VRAM Limit (%)" Style="{StaticResource FieldLabel}"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbTexRoomPct">
                                            <ComboBoxItem Tag="80" Content="80% (Maximum headroom, avoids spill)"/>
                                            <ComboBoxItem Tag="85" Content="85% (Recommended for 8 GB GPUs)"/>
                                            <ComboBoxItem Tag="88" Content="88%"/>
                                            <ComboBoxItem Tag="90" Content="90% (Default)"/>
                                            <ComboBoxItem Tag="92" Content="92%"/>
                                            <ComboBoxItem Tag="94" Content="94% (Aggressive)"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="Stops streaming extra world textures once process VRAM crosses this share of your DXGI budget." Style="{StaticResource Hint}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Texture Hard Budget" Style="{StaticResource FieldLabel}"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbTexBudget">
                                            <ComboBoxItem Tag="" Content="Auto (Follow % VRAM Limit)"/>
                                            <ComboBoxItem Tag="4096" Content="4096 MB Cap"/>
                                            <ComboBoxItem Tag="3072" Content="3072 MB Cap (Strong RAM/VRAM Saver)"/>
                                            <ComboBoxItem Tag="2560" Content="2560 MB Cap (Strict)"/>
                                            <ComboBoxItem Tag="2048" Content="2048 MB Cap (Minimum)"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="Hard ceiling on GPU-resident streamed textures (also cuts mirrored commit RAM 1:1)." Style="{StaticResource Hint}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Render Target Reserve" Style="{StaticResource FieldLabel}"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbTargetReserve">
                                            <ComboBoxItem Tag="3072" Content="3072 MB (Series X Default)"/>
                                            <ComboBoxItem Tag="1536" Content="1536 MB (Series S + DLSS Default)"/>
                                            <ComboBoxItem Tag="768" Content="768 MB"/>
                                            <ComboBoxItem Tag="512" Content="512 MB"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="VRAM headroom reserved for framebuffers &amp; render targets before world textures fill the card." Style="{StaticResource Hint}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Card Buffer Copies Cap" Style="{StaticResource FieldLabel}"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbMemoryCard">
                                            <ComboBoxItem Tag="" Content="Auto (4096 MB / 1536 MB with RT)"/>
                                            <ComboBoxItem Tag="2048" Content="2048 MB"/>
                                            <ComboBoxItem Tag="1536" Content="1536 MB"/>
                                            <ComboBoxItem Tag="1024" Content="1024 MB (Low RAM)"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="Caps GPU-side mirror buffers above shared system memory." Style="{StaticResource Hint}"/>
                                </StackPanel>
                            </Border>

                            <Border Style="{StaticResource Card}" Margin="0">
                                <StackPanel>
                                    <TextBlock Text="Memory Hooks &amp; Build Mode" Style="{StaticResource SectionHeader}"/>

                                    <Grid Margin="0,0,0,4">
                                        <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                        <TextBlock Grid.Column="0" Text="Write-Watch Hooks" Style="{StaticResource FieldLabel}"/>
                                        <ComboBox Grid.Column="1" x:Name="CmbHooks">
                                            <ComboBoxItem Tag="known" Content="KnownWrites (Default - Safe &amp; Fast)"/>
                                            <ComboBoxItem Tag="full" Content="Full Hooks (+GPU_ONLY textures, faster)"/>
                                            <ComboBoxItem Tag="off" Content="Off (Diagnostic baseline)"/>
                                        </ComboBox>
                                    </Grid>
                                    <TextBlock Text="Full Hooks improves speed on textures too, with occasional brief stale small textures." Style="{StaticResource Hint}" Margin="0,3,0,2"/>
                                </StackPanel>
                            </Border>
                        </StackPanel>

                        <!-- Right: System RAM Commit Trims -->
                        <Border Grid.Column="2" Style="{StaticResource Card}" Margin="0">
                            <StackPanel>
                                <TextBlock Text="System RAM &amp; Upload Pool Trims" Style="{StaticResource SectionHeader}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Staging Buffer Reuse Delay" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbStagingRest">
                                        <ComboBoxItem Tag="0" Content="0 ms (Immediate reuse - saves 0.5-1.5 GB RAM)"/>
                                        <ComboBoxItem Tag="250" Content="250 ms (Balanced Scarlett Default)"/>
                                        <ComboBoxItem Tag="2500" Content="2500 ms (Stock slow release)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="Upload staging blocks are often the #1 source of RAM commit bursts during streaming." Style="{StaticResource Hint}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Empty Staging Blocks Cap" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbStagingBlocks">
                                        <ComboBoxItem Tag="" Content="Auto (Up to 64 blocks when card has room)"/>
                                        <ComboBoxItem Tag="8" Content="8 Blocks (512 MB max)"/>
                                        <ComboBoxItem Tag="4" Content="4 Blocks (256 MB max - Recommended Saver)"/>
                                        <ComboBoxItem Tag="2" Content="2 Blocks (128 MB max)"/>
                                        <ComboBoxItem Tag="1" Content="1 Block (64 MB max)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="Each block is 64 MB of upload memory held between bursts." Style="{StaticResource Hint}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Spare Send Buffers Cap" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbSendSpare">
                                        <ComboBoxItem Tag="" Content="Auto (768 MB)"/>
                                        <ComboBoxItem Tag="256" Content="256 MB (Saves up to ~512 MB RAM)"/>
                                        <ComboBoxItem Tag="128" Content="128 MB (Saves up to ~640 MB RAM)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="A typical frame sends ~73-93 MB max, so 128 MB covers one full submission." Style="{StaticResource Hint}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="DirectStorage Staging" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbDStorage">
                                        <ComboBoxItem Tag="256" Content="256 MB (Default)"/>
                                        <ComboBoxItem Tag="128" Content="128 MB"/>
                                        <ComboBoxItem Tag="64" Content="64 MB (Low RAM)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="Floor for DirectStorage RPF archive decompression staging buffer." Style="{StaticResource Hint}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Idle Host Lists Release" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbListIdle">
                                        <ComboBoxItem Tag="10" Content="10 seconds (Default)"/>
                                        <ComboBoxItem Tag="5" Content="5 seconds (Reclaim faster)"/>
                                        <ComboBoxItem Tag="3" Content="3 seconds (Aggressive)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="Frees idle command lists (~0.84 MB each, ~200-400 MB total)." Style="{StaticResource Hint}"/>

                                <Grid Margin="0,0,0,4">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="185"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="In-Place Private Memory" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbInplace">
                                        <ComboBoxItem Tag="1:4096" Content="ON (Cap 4096 MB - Default)"/>
                                        <ComboBoxItem Tag="1:2048" Content="ON (Cap 2048 MB - Lower Working Set)"/>
                                        <ComboBoxItem Tag="1:1024" Content="ON (Cap 1024 MB)"/>
                                        <ComboBoxItem Tag="0:" Content="OFF (Do not pin private pages)"/>
                                    </ComboBox>
                                </Grid>
                                <TextBlock Text="Zero-copy private heaps lock pages into physical RAM when opened; capping or disabling lowers physical RAM usage." Style="{StaticResource Hint}" Margin="0,3,0,0"/>
                            </StackPanel>
                        </Border>
                    </Grid>
                </ScrollViewer>
            </TabItem>

            <!-- TAB 3: Paths, Build & Tools -->
            <TabItem x:Name="TabPaths" Header="Paths, Build &amp; Tools">
                <ScrollViewer VerticalScrollBarVisibility="Auto">
                    <StackPanel>
                        <Border Style="{StaticResource Card}">
                            <StackPanel>
                                <TextBlock Text="Game Dump &amp; Folders" Style="{StaticResource SectionHeader}"/>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="145"/><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Game Dump Folder" Style="{StaticResource FieldLabel}" FontWeight="SemiBold"/>
                                    <TextBox Grid.Column="1" x:Name="TxtGameDir" Margin="0,0,8,0"/>
                                    <Button Grid.Column="2" x:Name="BtnBrowseGame" Content="Browse..." Style="{StaticResource ActionBtn}"/>
                                </Grid>
                                <TextBlock Text="Must contain game_scarlett_master.exe. Saved automatically to game-folder.txt." Style="{StaticResource Hint}"/>

                                <WrapPanel Margin="0,4,0,0">
                                    <Button x:Name="BtnOpenLogs" Content="Open Logs Folder" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnOpenCache" Content="Open Shader Cache" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnOpenSaves" Content="Open Saves Folder" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnOpenSettings" Content="Open victory-settings.txt" Style="{StaticResource ActionBtn}"/>
                                </WrapPanel>
                            </StackPanel>
                        </Border>

                        <Border Style="{StaticResource Card}">
                            <StackPanel>
                                <TextBlock Text="Build Profile &amp; Shader Precompilation" Style="{StaticResource SectionHeader}"/>

                                <Grid Margin="0,0,0,8">
                                    <Grid.ColumnDefinitions><ColumnDefinition Width="145"/><ColumnDefinition Width="260"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
                                    <TextBlock Grid.Column="0" Text="Victory Build Profile" Style="{StaticResource FieldLabel}"/>
                                    <ComboBox Grid.Column="1" x:Name="CmbBuild">
                                        <ComboBoxItem Tag="diag" Content="diag (Overlay + Frame Log)"/>
                                        <ComboBoxItem Tag="release" Content="release (Minimal logging)"/>
                                    </ComboBox>
                                </Grid>

                                <CheckBox x:Name="ChkNoPrecompile" Content="Skip automatic ahead-of-time shader translation check (-NoPrecompile)"/>

                                <WrapPanel Margin="0,8,0,0">
                                    <Button x:Name="BtnPrecompile" Content="Precompile Shaders Now" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnDryRun" Content="Refresh Config Preview" Style="{StaticResource ActionBtn}"/>
                                </WrapPanel>
                            </StackPanel>
                        </Border>

                        <Border Style="{StaticResource Card}" Margin="0">
                            <StackPanel>
                                <TextBlock Text="Effective Environment Preview (-DryRun)" Style="{StaticResource SectionHeader}"/>
                                <TextBox x:Name="TxtDryRunPreview" Height="175" IsReadOnly="True" TextWrapping="NoWrap" AcceptsReturn="True"
                                         VerticalContentAlignment="Top" FontFamily="Consolas" FontSize="11"
                                         VerticalScrollBarVisibility="Auto" HorizontalScrollBarVisibility="Auto"
                                         Text="Click 'Refresh Config Preview' (or 'Preview Config') to inspect resolved VICTORY_* variables."/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>

            <!-- TAB 4: Setup & Beginner Guide -->
            <TabItem x:Name="TabSetupGuide" Header="Setup &amp; Guide">
                <ScrollViewer VerticalScrollBarVisibility="Auto">
                    <StackPanel>
                        <!-- Readiness Overview -->
                        <Border Style="{StaticResource Card}">
                            <Grid>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width="*"/>
                                    <ColumnDefinition Width="Auto"/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Grid.Column="0">
                                    <TextBlock x:Name="TxtGuideOverallStatus" Text="Checking readiness..." FontSize="14" FontWeight="Bold" Foreground="#F6C177"/>
                                    <TextBlock Text="New to Victory Scarlett? Complete Steps 1 to 3 below once, then pick a preset above and click PLAY SCARLETT." Style="{StaticResource Hint}" Margin="0,3,0,0"/>
                                </StackPanel>
                                <Button Grid.Column="1" x:Name="BtnRecheckSetup" Content="Re-check Status" Style="{StaticResource ActionBtn}" VerticalAlignment="Center"/>
                            </Grid>
                        </Border>

                        <!-- Step 1: Xbox Game Folder -->
                        <Border Style="{StaticResource Card}">
                            <StackPanel>
                                <Grid Margin="0,0,0,6">
                                    <TextBlock Text="Step 1 — Select Xbox Game Dump Folder (Required)" Style="{StaticResource SectionHeader}" Margin="0"/>
                                    <TextBlock x:Name="TxtStep1Status" Text="CHECKING..." FontSize="11" FontWeight="SemiBold" Foreground="#F6C177" HorizontalAlignment="Right" VerticalAlignment="Center"/>
                                </Grid>
                                <TextBlock x:Name="TxtStep1Path" Text="Selected folder: (none)" FontSize="11" Foreground="#9FB3CF" Margin="0,0,0,4"/>
                                <TextBlock Text="Select the extracted Xbox Series X|S game folder that directly contains game_scarlett_master.exe. Once set, the launcher saves it to game-folder.txt automatically." Style="{StaticResource Hint}"/>
                                <WrapPanel Margin="0,4,0,0">
                                    <Button x:Name="BtnGuideBrowseGame" Content="Browse Game Folder..." Style="{StaticResource ActionBtn}"/>
                                </WrapPanel>
                            </StackPanel>
                        </Border>

                        <!-- Step 2: NVIDIA DLSS & Frame Gen SDK -->
                        <Border Style="{StaticResource Card}">
                            <StackPanel>
                                <Grid Margin="0,0,0,6">
                                    <TextBlock Text="Step 2 — NVIDIA DLSS &amp; Frame Generation SDK (~70 MB, Optional)" Style="{StaticResource SectionHeader}" Margin="0"/>
                                    <TextBlock x:Name="TxtStep2Status" Text="CHECKING..." FontSize="11" FontWeight="SemiBold" Foreground="#F6C177" HorizontalAlignment="Right" VerticalAlignment="Center"/>
                                </Grid>
                                <TextBlock Text="Why install this? NVIDIA DLSS Super Resolution &amp; Frame Generation boost clarity and smoothness on RTX GPUs. Without these files, or on non-RTX GPUs, the game falls back to built-in FSR upscaling." Style="{StaticResource Hint}"/>
                                <TextBlock Text="Automatic setup (easiest): Click 'Install NVIDIA DLSS SDK (~70 MB)' below. It runs scripts\get-nvidia-sdks.ps1 (same as Get-NVIDIA-DLSS.cmd) and downloads only the required DLLs directly from NVIDIA's official GitHub (github.com/NVIDIA-RTX/Streamline) into nvidia-sdk\Streamline\bin\x64\ — free, no NVIDIA account needed." Style="{StaticResource Hint}"/>
                                <TextBlock Text="Manual fallback (if automated download is blocked): Click 'NVIDIA Releases Page', download streamline-sdk-v2.14.16.zip, and copy sl.interposer.dll, sl.common.dll, sl.dlss.dll, sl.dlss_g.dll, sl.reflex.dll, sl.pcl.dll, nvngx_dlss.dll, and nvngx_dlssg.dll from its bin\x64\ folder into nvidia-sdk\Streamline\bin\x64\." Style="{StaticResource Hint}"/>
                                <WrapPanel Margin="0,4,0,0">
                                    <Button x:Name="BtnGuideInstallSdk" Content="Install NVIDIA DLSS SDK (~70 MB)" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnGuideOpenSdkDir" Content="Open SDK Folder" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnGuideOpenSdkWeb" Content="NVIDIA Releases Page" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                                    <Button x:Name="BtnGuideUseFsr" Content="Use Built-in FSR (No SDK)" Style="{StaticResource ActionBtn}"/>
                                </WrapPanel>
                            </StackPanel>
                        </Border>

                        <!-- Step 3: Victory Binary -->
                        <Border Style="{StaticResource Card}">
                            <StackPanel>
                                <Grid Margin="0,0,0,6">
                                    <TextBlock Text="Step 3 — Victory Engine Binary (victory.exe, Required)" Style="{StaticResource SectionHeader}" Margin="0"/>
                                    <TextBlock x:Name="TxtStep3Status" Text="CHECKING..." FontSize="11" FontWeight="SemiBold" Foreground="#F6C177" HorizontalAlignment="Right" VerticalAlignment="Center"/>
                                </Grid>
                                <TextBlock Text="If you cloned the repository source code and target\diag\victory.exe is missing, click 'Build Victory Binary Now' (requires Rust / cargo installed with MSVC toolchain)." Style="{StaticResource Hint}"/>
                                <WrapPanel Margin="0,4,0,0">
                                    <Button x:Name="BtnGuideBuildBinary" Content="Build Victory Binary Now" Style="{StaticResource ActionBtn}"/>
                                </WrapPanel>
                            </StackPanel>
                        </Border>

                        <!-- Step 4: Beginner Quick Tips -->
                        <Border Style="{StaticResource Card}" Margin="0">
                            <StackPanel>
                                <TextBlock Text="Step 4 — Which Preset Should I Choose? &amp; First-Launch Tips" Style="{StaticResource SectionHeader}"/>
                                <TextBlock Text="• 32+ GB RAM + RTX GPU: Start with 'Balanced Smooth' (540p DLSS Performance + Frame Gen 2X). Best smoothness out of the box." Style="{StaticResource Hint}"/>
                                <TextBlock Text="• 16–24 GB RAM or 8 GB GPU: Use 'Low RAM &amp; 8GB VRAM' (High textures -1 mip + trimmed upload pools) or 'Ultra Low RAM' to avoid out-of-memory stutters/crashes." Style="{StaticResource Hint}"/>
                                <TextBlock Text="• AMD / Intel GPU or no NVIDIA SDK: Choose DLSS Mode = Off and Frame Gen = Off (or click 'Use Built-in FSR')." Style="{StaticResource Hint}"/>
                                <TextBlock Text="• First Launch Shader Precompilation: On your very first run (or after switching Ray Tracing / Probe Rays), a console window precompiles thousands of Xbox shaders once. This can take several minutes — wait for it to finish cleanly." Style="{StaticResource Hint}"/>
                                <TextBlock Text="• In-Game Hotkeys: Press F1 to adjust DLSS, Texture Quality, or VRAM caps live; press Insert to show or hide the FPS / GPU / RAM overlay." Style="{StaticResource Hint}" Margin="0"/>
                            </StackPanel>
                        </Border>
                    </StackPanel>
                </ScrollViewer>
            </TabItem>
        </TabControl>

        <!-- Action Footer -->
        <Border Grid.Row="4" Style="{StaticResource Card}" Margin="0" Padding="14,10">
            <Grid>
                <Grid.ColumnDefinitions>
                    <ColumnDefinition Width="*"/>
                    <ColumnDefinition Width="Auto"/>
                </Grid.ColumnDefinitions>
                <WrapPanel Grid.Column="0" VerticalAlignment="Center">
                    <Button x:Name="BtnSave" Content="Save Settings" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                    <Button x:Name="BtnFooterDryRun" Content="Preview Config" Style="{StaticResource ActionBtn}" Margin="0,0,8,0"/>
                    <Button x:Name="BtnResetDefault" Content="Reset to Balanced" Style="{StaticResource ActionBtn}"/>
                </WrapPanel>
                <Button Grid.Column="1" x:Name="BtnPlay" Content="PLAY SCARLETT" Style="{StaticResource PlayBtn}"/>
            </Grid>
        </Border>
    </Grid>
</Window>
"@

#region Headless Smoke Test helper verification (XAML & full UI wiring verified below before ShowDialog)
if ($HeadlessSmokeTest) {
    foreach ($p in $PresetOrder) {
        $testCfg = [ordered]@{}
        foreach ($k in $Presets[$p].Values.Keys) { $testCfg[$k] = $Presets[$p].Values[$k] }
        $matched = Find-MatchingPreset $testCfg
        if ($matched -ne $p) { throw "Preset round-trip mismatch: expected $p, got $matched" }
        $tmpSettings = Join-Path $env:TEMP "victory-launcher-smoke-$p.txt"
        Remove-Item -LiteralPath $tmpSettings -Force -ErrorAction SilentlyContinue
        Write-VictorySettingsFile -Path $tmpSettings -Updates $testCfg
        $readBack = Read-KeyValueFile -Path $tmpSettings -KeyPattern 'VICTORY_[A-Z0-9_]+'
        Remove-Item -LiteralPath $tmpSettings -Force -ErrorAction SilentlyContinue
        foreach ($k in $testCfg.Keys) {
            $want = [string]$testCfg[$k]
            $got = if ($readBack.Contains($k)) { $readBack[$k] } else { '' }
            if ($got -ne $want) { throw "Settings round-trip mismatch on preset $p key $k`: '$want' vs '$got'" }
        }
        $argsOut = Build-PlayArgs -Cfg $testCfg -Prefs @{ LAUNCHER_BUILD = 'diag'; LAUNCHER_AUTOSTART = '1'; LAUNCHER_NOPRECOMPILE = '0' } -GamePath 'D:\Games\GTA6.Xbox.v1.0.2.1' -DryRun
        if (-not ($argsOut -contains '-DryRun')) { throw "Missing -DryRun in Build-PlayArgs for $p" }
    }
}
#endregion

$reader = [System.Xml.XmlNodeReader]::new($Xaml)
$window = [Windows.Markup.XamlReader]::Load($reader)

function Ctrl([string]$Name) { $window.FindName($Name) }

function Select-ComboByTag($Combo, [string]$Tag) {
    foreach ($item in $Combo.Items) {
        if ([string]$item.Tag -eq $Tag) {
            $Combo.SelectedItem = $item
            return
        }
    }
    if ($Combo.Items.Count -gt 0) { $Combo.SelectedIndex = 0 }
}

function Get-ComboTag($Combo, [string]$Fallback = '') {
    if ($Combo.SelectedItem -and $null -ne $Combo.SelectedItem.Tag) {
        return [string]$Combo.SelectedItem.Tag
    }
    return $Fallback
}

$PresetButtonMap = [ordered]@{
    'balanced'  = 'BtnPresetBalanced'
    'low-ram'   = 'BtnPresetLowRam'
    'ultra-low' = 'BtnPresetUltraLow'
    'quality'   = 'BtnPresetQuality'
    'series-x'  = 'BtnPresetSeriesX'
}

$script:SuppressUpdates = $false

function Get-UiConfig {
    $inplaceParts = (Get-ComboTag (Ctrl 'CmbInplace') '1:4096') -split ':'
    $hooks = Get-ComboTag (Ctrl 'CmbHooks') 'known'
    [ordered]@{
        VICTORY_CONSOLE                  = Get-ComboTag (Ctrl 'CmbConsole') 'series-s'
        VICTORY_RAY_TRACING              = Get-ComboTag (Ctrl 'CmbRayTracing') '0'
        VICTORY_DLSS_MODE                = Get-ComboTag (Ctrl 'CmbDlssMode') 'performance'
        VICTORY_DLSS_SIZE                = Get-ComboTag (Ctrl 'CmbDlssSize') 'dlss'
        VICTORY_DLSS_PRESET              = Get-ComboTag (Ctrl 'CmbDlssPreset') 'default'
        VICTORY_FRAMEGEN                 = Get-ComboTag (Ctrl 'CmbFrameGen') '1'
        VICTORY_FRAMEGEN_X               = Get-ComboTag (Ctrl 'CmbFrameGenX') '2'
        VICTORY_TEXTURE_QUALITY          = Get-ComboTag (Ctrl 'CmbTextureQuality') 'full'
        VICTORY_TEXTURE_ROOM_PERCENT     = Get-ComboTag (Ctrl 'CmbTexRoomPct') '90'
        VICTORY_TEXTURE_BUDGET_MB        = Get-ComboTag (Ctrl 'CmbTexBudget') ''
        VICTORY_CARD_ROOM_FOR_TARGETS_MB = Get-ComboTag (Ctrl 'CmbTargetReserve') '1536'
        VICTORY_STAGING_REST_MS          = Get-ComboTag (Ctrl 'CmbStagingRest') '250'
        VICTORY_STAGING_SPARE_BLOCKS     = Get-ComboTag (Ctrl 'CmbStagingBlocks') ''
        VICTORY_SEND_SPARE_MB            = Get-ComboTag (Ctrl 'CmbSendSpare') ''
        VICTORY_DSTORAGE_STAGING_MB      = Get-ComboTag (Ctrl 'CmbDStorage') '256'
        VICTORY_LIST_POOL_IDLE_S         = Get-ComboTag (Ctrl 'CmbListIdle') '10'
        VICTORY_MEMORY_CARD_MB           = Get-ComboTag (Ctrl 'CmbMemoryCard') ''
        VICTORY_INPLACE                  = $inplaceParts[0]
        VICTORY_INPLACE_MB               = if ($inplaceParts.Count -gt 1) { $inplaceParts[1] } else { '' }
        VICTORY_HEAP_PACK                = if ((Ctrl 'ChkHeapPack').IsChecked) { '1' } else { '0' }
        VICTORY_KNOWN_WRITES             = if ($hooks -eq 'off') { '0' } else { '1' }
        VICTORY_GPU_ONLY                 = if ($hooks -eq 'full') { '1' } else { '0' }
        VICTORY_PROBE_RAYS               = if ((Ctrl 'ChkProbeRays').IsChecked) { '1' } else { '0' }
        VICTORY_OVERLAY                  = if ((Ctrl 'ChkOverlay').IsChecked) { '1' } else { '0' }
    }
}

function Get-UiPrefs {
    [ordered]@{
        LAUNCHER_BUILD          = Get-ComboTag (Ctrl 'CmbBuild') 'diag'
        LAUNCHER_AUTOSTART      = if ((Ctrl 'ChkAutoStart').IsChecked) { '1' } else { '0' }
        LAUNCHER_NOPRECOMPILE   = if ((Ctrl 'ChkNoPrecompile').IsChecked) { '1' } else { '0' }
        LAUNCHER_CLOSE_ON_START = if ((Ctrl 'ChkCloseOnLaunch').IsChecked) { '1' } else { '0' }
    }
}

function Update-UxState {
    $cfg = Get-UiConfig
    $match = Find-MatchingPreset $cfg

    # Highlight active preset card
    foreach ($pKey in $PresetButtonMap.Keys) {
        $btn = Ctrl $PresetButtonMap[$pKey]
        if ($pKey -eq $match) {
            $btn.Background = '#1E3960'
            $btn.BorderBrush = '#3B82F6'
        } else {
            $btn.Background = '#182133'
            $btn.BorderBrush = '#2B3A54'
        }
    }

    $seriesX = $cfg['VICTORY_CONSOLE'] -eq 'series-x'
    $rtOn = $cfg['VICTORY_RAY_TRACING'] -eq '1'
    $fgOn = $cfg['VICTORY_FRAMEGEN'] -eq '1'
    $dlssOn = $cfg['VICTORY_DLSS_MODE'] -ne 'off'

    # Smart control enable/disable rules so users never hit silent incompatibilities
    (Ctrl 'CmbDlssMode').IsEnabled = (-not $seriesX)
    (Ctrl 'CmbDlssSize').IsEnabled = (-not $seriesX -and $dlssOn)
    (Ctrl 'CmbDlssPreset').IsEnabled = (-not $seriesX -and $dlssOn)
    (Ctrl 'CmbFrameGen').IsEnabled = (-not $seriesX -and -not $rtOn)
    (Ctrl 'CmbFrameGenX').IsEnabled = (-not $seriesX -and -not $rtOn -and $fgOn)
    (Ctrl 'ChkProbeRays').IsEnabled = (-not $rtOn)

    $noteCtrl = Ctrl 'TxtDisplayGuardNote'
    if ($seriesX) {
        $noteCtrl.Text = 'Series X uses the game''s built-in upscaler: NVIDIA DLSS & Frame Generation are disabled.'
        $noteCtrl.Visibility = 'Visible'
    } elseif ($rtOn) {
        $noteCtrl.Text = 'Ray Tracing ON: DLSS Frame Generation is temporarily disabled while RT is active.'
        $noteCtrl.Visibility = 'Visible'
    } else {
        $noteCtrl.Text = ''
        $noteCtrl.Visibility = 'Collapsed'
    }

    $badge = Ctrl 'TxtPresetBadge'
    $desc = Ctrl 'TxtPresetDesc'
    $ramEst = Ctrl 'TxtRamEstimate'
    $playBtn = Ctrl 'BtnPlay'

    if ($match -eq 'custom') {
        $badge.Text = 'CUSTOM'
        $desc.Text = "Custom configuration — Textures: $($cfg['VICTORY_TEXTURE_QUALITY']), VRAM Limit: $($cfg['VICTORY_TEXTURE_ROOM_PERCENT'])%, Staging Rest: $($cfg['VICTORY_STAGING_REST_MS']) ms."
        $ramEst.Text = "Custom RAM profile | Staging Rest: $($cfg['VICTORY_STAGING_REST_MS']) ms"
        $playBtn.Content = 'PLAY SCARLETT (CUSTOM)'
    } else {
        $p = $Presets[$match]
        $badge.Text = $p.Badge.ToUpperInvariant()
        $desc.Text = "$($p.Title): $($p.Impact)"
        $ramEst.Text = $p.RamEstimate
        $playBtn.Content = "PLAY SCARLETT — $($p.Title.ToUpperInvariant())"
    }

    $texCap = if ($cfg['VICTORY_TEXTURE_BUDGET_MB']) { "$($cfg['VICTORY_TEXTURE_BUDGET_MB']) MB cap" } else { "$($cfg['VICTORY_TEXTURE_ROOM_PERCENT'])% VRAM limit" }
    $sendCap = if ($cfg['VICTORY_SEND_SPARE_MB']) { "$($cfg['VICTORY_SEND_SPARE_MB']) MB" } else { '768 MB (auto)' }
    $blkCap = if ($cfg['VICTORY_STAGING_SPARE_BLOCKS']) { "$($cfg['VICTORY_STAGING_SPARE_BLOCKS']) blocks" } else { 'auto' }
    (Ctrl 'TxtQuickMemSummary').Text = "Textures: $($cfg['VICTORY_TEXTURE_QUALITY']) ($texCap) | Target Reserve: $($cfg['VICTORY_CARD_ROOM_FOR_TARGETS_MB']) MB | Staging Rest: $($cfg['VICTORY_STAGING_REST_MS']) ms ($blkCap) | Send Spare: $sendCap"
    Refresh-ReadinessStatus | Out-Null
}

function Apply-ConfigToUi([hashtable]$Cfg) {
    $script:SuppressUpdates = $true
    try {
        Select-ComboByTag (Ctrl 'CmbConsole') $Cfg['VICTORY_CONSOLE']
        Select-ComboByTag (Ctrl 'CmbRayTracing') $Cfg['VICTORY_RAY_TRACING']
        Select-ComboByTag (Ctrl 'CmbDlssMode') $Cfg['VICTORY_DLSS_MODE']
        Select-ComboByTag (Ctrl 'CmbDlssSize') $Cfg['VICTORY_DLSS_SIZE']
        Select-ComboByTag (Ctrl 'CmbDlssPreset') $Cfg['VICTORY_DLSS_PRESET']
        Select-ComboByTag (Ctrl 'CmbFrameGen') $Cfg['VICTORY_FRAMEGEN']
        Select-ComboByTag (Ctrl 'CmbFrameGenX') $Cfg['VICTORY_FRAMEGEN_X']
        Select-ComboByTag (Ctrl 'CmbTextureQuality') $Cfg['VICTORY_TEXTURE_QUALITY']
        Select-ComboByTag (Ctrl 'CmbTexRoomPct') $Cfg['VICTORY_TEXTURE_ROOM_PERCENT']
        Select-ComboByTag (Ctrl 'CmbTexBudget') $Cfg['VICTORY_TEXTURE_BUDGET_MB']
        Select-ComboByTag (Ctrl 'CmbTargetReserve') $Cfg['VICTORY_CARD_ROOM_FOR_TARGETS_MB']
        Select-ComboByTag (Ctrl 'CmbStagingRest') $Cfg['VICTORY_STAGING_REST_MS']
        Select-ComboByTag (Ctrl 'CmbStagingBlocks') $Cfg['VICTORY_STAGING_SPARE_BLOCKS']
        Select-ComboByTag (Ctrl 'CmbSendSpare') $Cfg['VICTORY_SEND_SPARE_MB']
        Select-ComboByTag (Ctrl 'CmbDStorage') $Cfg['VICTORY_DSTORAGE_STAGING_MB']
        Select-ComboByTag (Ctrl 'CmbListIdle') $Cfg['VICTORY_LIST_POOL_IDLE_S']
        Select-ComboByTag (Ctrl 'CmbMemoryCard') $Cfg['VICTORY_MEMORY_CARD_MB']
        $inplaceTag = if ($Cfg['VICTORY_INPLACE'] -eq '0') { '0:' } elseif ($Cfg['VICTORY_INPLACE_MB']) { "1:$($Cfg['VICTORY_INPLACE_MB'])" } else { '1:4096' }
        Select-ComboByTag (Ctrl 'CmbInplace') $inplaceTag
        $hooksTag = if ($Cfg['VICTORY_GPU_ONLY'] -eq '1') { 'full' } elseif ($Cfg['VICTORY_KNOWN_WRITES'] -eq '0') { 'off' } else { 'known' }
        Select-ComboByTag (Ctrl 'CmbHooks') $hooksTag
        (Ctrl 'ChkHeapPack').IsChecked = ($Cfg['VICTORY_HEAP_PACK'] -ne '0')
        (Ctrl 'ChkProbeRays').IsChecked = ($Cfg['VICTORY_PROBE_RAYS'] -ne '0')
        (Ctrl 'ChkOverlay').IsChecked = ($Cfg['VICTORY_OVERLAY'] -eq '1')
    } finally {
        $script:SuppressUpdates = $false
    }
    Update-UxState
}

function Refresh-HardwareInfoOnce {
    if ($script:HardwareInfoDone) { return }
    $script:HardwareInfoDone = $true
    try {
        $cs = Get-CimInstance Win32_ComputerSystem -ErrorAction SilentlyContinue
        $ramGb = if ($cs) { [math]::Round($cs.TotalPhysicalMemory / 1GB, 1) } else { '?' }
        $gpus = Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name
        $gpuText = if ($gpus) { ($gpus | Select-Object -First 2) -join ' / ' } else { 'Unknown GPU' }
        (Ctrl 'TxtHardwareInfo').Text = "GPU: $gpuText   |   System RAM: $ramGb GB"
    } catch {
        (Ctrl 'TxtHardwareInfo').Text = 'Hardware summary unavailable'
    }
}

function Get-ReadinessState {
    $cfg = Get-UiConfig
    $gamePath = (Ctrl 'TxtGameDir').Text.Trim().Trim('"')
    $gameReady = [bool]($gamePath -and (Test-SafeLeaf (Join-Path $gamePath 'game_scarlett_master.exe')))

    $sdkBin = Join-Path $root 'nvidia-sdk\Streamline\bin\x64'
    $sdkReady = (Test-SafeLeaf (Join-Path $sdkBin 'sl.interposer.dll')) -and
                (Test-SafeLeaf (Join-Path $sdkBin 'sl.dlss.dll')) -and
                (Test-SafeLeaf (Join-Path $sdkBin 'sl.dlss_g.dll'))

    $build = Get-ComboTag (Ctrl 'CmbBuild') 'diag'
    $binPath = Join-Path $root "target\$build\victory.exe"
    $binReady = Test-SafeLeaf $binPath
    $wantsDlssOrFg = ($cfg['VICTORY_CONSOLE'] -eq 'series-s') -and (($cfg['VICTORY_DLSS_MODE'] -ne 'off') -or ($cfg['VICTORY_FRAMEGEN'] -eq '1'))

    [ordered]@{
        GamePath      = $gamePath
        GameReady     = $gameReady
        SdkReady      = $sdkReady
        Build         = $build
        BinaryPath    = $binPath
        BinaryReady   = $binReady
        WantsDlssOrFg = $wantsDlssOrFg
    }
}

function Refresh-ReadinessStatus {
    Refresh-HardwareInfoOnce
    $r = Get-ReadinessState

    if ($r.SdkReady) {
        (Ctrl 'TxtDlssStatus').Text = 'NVIDIA DLSS + FG SDK: Ready'
        (Ctrl 'TxtDlssStatus').Foreground = '#6ED39D'
        (Ctrl 'TxtStep2Status').Text = 'INSTALLED'
        (Ctrl 'TxtStep2Status').Foreground = '#6ED39D'
    } else {
        (Ctrl 'TxtDlssStatus').Text = 'NVIDIA SDK Missing (See Setup Guide)'
        (Ctrl 'TxtDlssStatus').Foreground = '#F6C177'
        (Ctrl 'TxtStep2Status').Text = 'NOT INSTALLED (OPTIONAL)'
        (Ctrl 'TxtStep2Status').Foreground = '#F6C177'
    }

    if ($r.BinaryReady) {
        $info = Get-Item -LiteralPath $r.BinaryPath -ErrorAction SilentlyContinue
        $stamp = if ($info) { $info.LastWriteTime.ToString('yyyy-MM-dd HH:mm') } else { 'ready' }
        (Ctrl 'TxtBuildStatus').Text = "Binary ($($r.Build)): built $stamp"
        (Ctrl 'TxtBuildStatus').Foreground = '#97ABC7'
        (Ctrl 'TxtStep3Status').Text = 'READY'
        (Ctrl 'TxtStep3Status').Foreground = '#6ED39D'
    } else {
        (Ctrl 'TxtBuildStatus').Text = "Binary ($($r.Build)): Not built yet"
        (Ctrl 'TxtBuildStatus').Foreground = '#F38BA8'
        (Ctrl 'TxtStep3Status').Text = 'NOT BUILT'
        (Ctrl 'TxtStep3Status').Foreground = '#F38BA8'
    }

    if ($r.GameReady) {
        (Ctrl 'TxtStep1Status').Text = 'READY'
        (Ctrl 'TxtStep1Status').Foreground = '#6ED39D'
        (Ctrl 'TxtStep1Path').Text = "Selected folder: $($r.GamePath)"
    } else {
        (Ctrl 'TxtStep1Status').Text = 'MISSING'
        (Ctrl 'TxtStep1Status').Foreground = '#F38BA8'
        (Ctrl 'TxtStep1Path').Text = if ($r.GamePath) { "Selected folder (game_scarlett_master.exe missing): $($r.GamePath)" } else { 'Selected folder: (none selected yet)' }
    }

    $needsSdkAction = ($r.WantsDlssOrFg -and -not $r.SdkReady)
    $needsAnySetup = (-not $r.GameReady) -or (-not $r.BinaryReady) -or $needsSdkAction

    (Ctrl 'BtnBannerGame').Visibility = if ($r.GameReady) { 'Collapsed' } else { 'Visible' }
    (Ctrl 'BtnBannerSdk').Visibility = if ($r.SdkReady) { 'Collapsed' } else { 'Visible' }
    (Ctrl 'BtnBannerUseFsr').Visibility = if ($needsSdkAction) { 'Visible' } else { 'Collapsed' }
    (Ctrl 'BtnBannerBuild').Visibility = if ($r.BinaryReady) { 'Collapsed' } else { 'Visible' }

    if ($needsAnySetup) {
        $missing = New-Object System.Collections.Generic.List[string]
        if (-not $r.GameReady) { $missing.Add('Game dump folder') }
        if ($needsSdkAction) { $missing.Add('NVIDIA DLSS SDK (or switch to FSR)') }
        if (-not $r.BinaryReady) { $missing.Add("victory.exe ($($r.Build))") }
        (Ctrl 'TxtSetupAlertTitle').Text = 'First-Time Setup Needed'
        (Ctrl 'TxtSetupAlertDetail').Text = 'Missing: ' + ($missing -join '  |  ')
        (Ctrl 'SetupAlertBar').Visibility = 'Visible'
    } else {
        (Ctrl 'SetupAlertBar').Visibility = 'Collapsed'
    }

    if ($r.GameReady -and $r.BinaryReady) {
        $guideNote = if ($r.SdkReady) { 'Setup Complete — Game folder, NVIDIA DLSS SDK, and binary are ready.' } else { 'Core Setup Complete — Game folder & binary ready (NVIDIA SDK optional for FSR).' }
        (Ctrl 'TxtGuideOverallStatus').Text = $guideNote
        (Ctrl 'TxtGuideOverallStatus').Foreground = '#6ED39D'
    } else {
        (Ctrl 'TxtGuideOverallStatus').Text = 'Setup Incomplete — Complete Steps 1 to 3 below before launching.'
        (Ctrl 'TxtGuideOverallStatus').Foreground = '#F6C177'
    }
    return $r
}

function Save-AllSettings([switch]$Silent) {
    $gamePath = (Ctrl 'TxtGameDir').Text.Trim().Trim('"')
    if ($gamePath) {
        if ((Test-SafeLeaf $gamePath) -and $gamePath.EndsWith('.exe')) { $gamePath = Split-Path -Parent $gamePath }
        Set-Content -LiteralPath $rememberedGameFile -Value $gamePath -Encoding utf8
    }
    $cfg = Get-UiConfig
    $prefs = Get-UiPrefs
    Write-VictorySettingsFile -Path $settingsFile -Updates $cfg
    Write-SimplePrefsFile -Path $prefsFile -Prefs $prefs
    if (-not $Silent) {
        (Ctrl 'TxtStatusLine').Text = "Saved settings to $settingsFile ($(Get-Date -Format 'HH:mm:ss'))"
        (Ctrl 'TxtStatusLine').Foreground = '#6ED39D'
    }
}

function Select-GameFolderDialog {
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Select your Xbox dump folder containing game_scarlett_master.exe'
    $cur = (Ctrl 'TxtGameDir').Text.Trim()
    if ($cur -and (Test-Path -LiteralPath $cur -ErrorAction SilentlyContinue)) { $dlg.SelectedPath = $cur }
    if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
        (Ctrl 'TxtGameDir').Text = $dlg.SelectedPath
        if (Test-SafeLeaf (Join-Path $dlg.SelectedPath 'game_scarlett_master.exe')) {
            Set-Content -LiteralPath $rememberedGameFile -Value $dlg.SelectedPath -Encoding utf8
            (Ctrl 'TxtStatusLine').Text = 'Valid game folder saved to game-folder.txt.'
            (Ctrl 'TxtStatusLine').Foreground = '#6ED39D'
        } else {
            (Ctrl 'TxtStatusLine').Text = 'Warning: game_scarlett_master.exe was not found in that folder.'
            (Ctrl 'TxtStatusLine').Foreground = '#F6C177'
        }
        Refresh-ReadinessStatus | Out-Null
    }
}

function Start-WatchedPowerShellTask([string]$Title, [string]$Command) {
    if ($script:ActiveTimer) {
        $script:ActiveTimer.Stop()
        $script:ActiveTimer = $null
    }
    $wrapped = "$Command; Write-Host ''; Write-Host 'You can close this window now.' -ForegroundColor Cyan"
    (Ctrl 'TxtStatusLine').Text = "$Title running in PowerShell window..."
    (Ctrl 'TxtStatusLine').Foreground = '#7CC0FF'
    $proc = Start-Process -FilePath 'powershell.exe' -WorkingDirectory $root -ArgumentList @('-NoExit', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', $wrapped) -PassThru
    $timer = New-Object System.Windows.Threading.DispatcherTimer
    $timer.Interval = [TimeSpan]::FromSeconds(1)
    $timer.Add_Tick({
        param($s, $e)
        if ($proc.HasExited) {
            $s.Stop()
            Refresh-ReadinessStatus | Out-Null
            if ($proc.ExitCode -eq 0) {
                (Ctrl 'TxtStatusLine').Text = "$Title finished successfully."
                (Ctrl 'TxtStatusLine').Foreground = '#6ED39D'
            } else {
                (Ctrl 'TxtStatusLine').Text = "$Title exited with code $($proc.ExitCode). Check console output."
                (Ctrl 'TxtStatusLine').Foreground = '#F6C177'
            }
        }
    })
    $script:ActiveTimer = $timer
    $timer.Start()
}

function Install-NvidiaSdk {
    $sdkScript = Join-Path $PSScriptRoot 'get-nvidia-sdks.ps1'
    if (-not (Test-SafeLeaf $sdkScript)) {
        [System.Windows.MessageBox]::Show("Could not find $sdkScript.", 'SDK Installer Missing', 'OK', 'Error') | Out-Null
        return
    }
    Start-WatchedPowerShellTask -Title 'NVIDIA DLSS + FG SDK download' -Command "& `"$sdkScript`""
}

function Start-VictoryBuild {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        [System.Windows.MessageBox]::Show(
            "Rust (`cargo`) was not found on PATH.`n`nTo build from source:`n1. Install Rust 1.98.1 + Visual Studio C++ Build Tools (https://rustup.rs)`n2. Reopen the launcher and click 'Build Victory Binary Now'.",
            'Rust Toolchain Required',
            'OK',
            'Information'
        ) | Out-Null
        return
    }
    $build = Get-ComboTag (Ctrl 'CmbBuild') 'diag'
    $cmd = if ($build -eq 'release') {
        'cargo build --release -p victory --locked'
    } else {
        'cargo build --profile diag -p victory --features diagnostics --locked'
    }
    Start-WatchedPowerShellTask -Title "Building Victory ($build)" -Command $cmd
}

function Set-UseFsrFallback {
    Select-ComboByTag (Ctrl 'CmbDlssMode') 'off'
    Select-ComboByTag (Ctrl 'CmbFrameGen') '0'
    Update-UxState
    Save-AllSettings -Silent
    (Ctrl 'TxtStatusLine').Text = 'Switched to built-in FSR (DLSS & Frame Gen turned off — no NVIDIA SDK required).'
    (Ctrl 'TxtStatusLine').Foreground = '#6ED39D'
}

function Invoke-GameScript([switch]$DryRun, [switch]$OnlyPrecompile) {
    $r = Refresh-ReadinessStatus
    if (-not $r.GameReady) {
        (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabSetupGuide')
        [System.Windows.MessageBox]::Show(
            "Invalid game dump folder or game_scarlett_master.exe was not found.`nComplete Step 1 in the 'Setup & Guide' tab first.",
            'Game Folder Required',
            'OK',
            'Warning'
        ) | Out-Null
        return
    }
    if (-not $DryRun -and -not $r.BinaryReady) {
        (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabSetupGuide')
        [System.Windows.MessageBox]::Show(
            "Victory binary target\$($r.Build)\victory.exe was not found.`nRun Step 3 ('Build Victory Binary Now') in 'Setup & Guide' first.",
            'Victory Binary Not Built',
            'OK',
            'Warning'
        ) | Out-Null
        return
    }
    Save-AllSettings -Silent
    $cfg = Get-UiConfig
    $prefs = Get-UiPrefs
    $playArgs = Build-PlayArgs -Cfg $cfg -Prefs $prefs -GamePath $r.GamePath -DryRun:$DryRun -OnlyPrecompile:$OnlyPrecompile

    if ($DryRun) {
        $output = & powershell.exe @playArgs 2>&1 | Out-String
        (Ctrl 'TxtDryRunPreview').Text = $output.Trim()
        (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabPaths')
        (Ctrl 'TxtStatusLine').Text = 'Effective configuration refreshed in Preview panel.'
        (Ctrl 'TxtStatusLine').Foreground = '#7CC0FF'
        return
    }

    (Ctrl 'TxtStatusLine').Text = if ($OnlyPrecompile) { 'Precompiling shaders in PowerShell...' } else { "Launching game ($(Find-MatchingPreset $cfg))..." }
    (Ctrl 'TxtStatusLine').Foreground = '#7CC0FF'
    $quoted = ($playArgs | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
    if ($OnlyPrecompile) {
        Start-Process -FilePath 'powershell.exe' -WorkingDirectory $root -ArgumentList "-NoExit $quoted" | Out-Null
    } else {
        Start-Process -FilePath 'powershell.exe' -WorkingDirectory $root -ArgumentList $quoted | Out-Null
        if ($prefs['LAUNCHER_CLOSE_ON_START'] -eq '1') {
            $window.Close()
        }
    }
}

# Populate initial state
$initialGame = Resolve-InitialGameFolder $Game
(Ctrl 'TxtGameDir').Text = $initialGame
$initPrefs = Read-KeyValueFile -Path $prefsFile -KeyPattern 'LAUNCHER_[A-Z0-9_]+'
Select-ComboByTag (Ctrl 'CmbBuild') $(if ($initPrefs['LAUNCHER_BUILD']) { $initPrefs['LAUNCHER_BUILD'] } else { 'diag' })
(Ctrl 'ChkAutoStart').IsChecked = ($initPrefs['LAUNCHER_AUTOSTART'] -eq '1')
(Ctrl 'ChkNoPrecompile').IsChecked = ($initPrefs['LAUNCHER_NOPRECOMPILE'] -eq '1')
(Ctrl 'ChkCloseOnLaunch').IsChecked = ($initPrefs['LAUNCHER_CLOSE_ON_START'] -eq '1')

$initCfg = Load-CurrentConfig
if ($ApplyPreset -and $Presets.Contains($ApplyPreset)) {
    $initCfg = $Presets[$ApplyPreset].Values
}
Apply-ConfigToUi $initCfg
$initReadiness = Refresh-ReadinessStatus
if (-not $HeadlessSmokeTest -and (-not $initReadiness.GameReady -or -not $initReadiness.BinaryReady)) {
    (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabSetupGuide')
    (Ctrl 'TxtStatusLine').Text = 'First-time setup incomplete — follow Steps 1-3 in Setup & Guide.'
    (Ctrl 'TxtStatusLine').Foreground = '#F6C177'
}

# Wire preset buttons
(Ctrl 'BtnPresetBalanced').Add_Click({ Apply-ConfigToUi $Presets['balanced'].Values })
(Ctrl 'BtnPresetLowRam').Add_Click({ Apply-ConfigToUi $Presets['low-ram'].Values })
(Ctrl 'BtnPresetUltraLow').Add_Click({ Apply-ConfigToUi $Presets['ultra-low'].Values })
(Ctrl 'BtnPresetQuality').Add_Click({ Apply-ConfigToUi $Presets['quality'].Values })
(Ctrl 'BtnPresetSeriesX').Add_Click({ Apply-ConfigToUi $Presets['series-x'].Values })

# Live update listeners
foreach ($ctrlName in 'CmbConsole', 'CmbRayTracing', 'CmbDlssMode', 'CmbDlssSize', 'CmbDlssPreset', 'CmbFrameGen', 'CmbFrameGenX', 'CmbTextureQuality', 'CmbTexRoomPct', 'CmbTexBudget', 'CmbTargetReserve', 'CmbStagingRest', 'CmbStagingBlocks', 'CmbSendSpare', 'CmbDStorage', 'CmbListIdle', 'CmbMemoryCard', 'CmbInplace', 'CmbHooks', 'CmbBuild') {
    (Ctrl $ctrlName).Add_SelectionChanged({
        if (-not $script:SuppressUpdates) {
            Update-UxState
        }
    })
}
foreach ($chkName in 'ChkHeapPack', 'ChkProbeRays', 'ChkOverlay') {
    $cb = Ctrl $chkName
    $cb.Add_Checked({ if (-not $script:SuppressUpdates) { Update-UxState } })
    $cb.Add_Unchecked({ if (-not $script:SuppressUpdates) { Update-UxState } })
}

# Navigation, Setup Wizard & Browse buttons
(Ctrl 'BtnGoMemoryTab').Add_Click({ (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabMemory') })
(Ctrl 'BtnBannerGuide').Add_Click({ (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabSetupGuide') })
(Ctrl 'BtnBannerGame').Add_Click({ Select-GameFolderDialog })
(Ctrl 'BtnGuideBrowseGame').Add_Click({ Select-GameFolderDialog })
(Ctrl 'BtnBrowseGame').Add_Click({ Select-GameFolderDialog })
(Ctrl 'BtnBannerSdk').Add_Click({ Install-NvidiaSdk })
(Ctrl 'BtnGuideInstallSdk').Add_Click({ Install-NvidiaSdk })
(Ctrl 'BtnBannerUseFsr').Add_Click({ Set-UseFsrFallback })
(Ctrl 'BtnGuideUseFsr').Add_Click({ Set-UseFsrFallback })
(Ctrl 'BtnBannerBuild').Add_Click({ Start-VictoryBuild })
(Ctrl 'BtnGuideBuildBinary').Add_Click({ Start-VictoryBuild })
(Ctrl 'BtnRecheckSetup').Add_Click({
    Refresh-ReadinessStatus | Out-Null
    (Ctrl 'TxtStatusLine').Text = "Setup status re-checked ($(Get-Date -Format 'HH:mm:ss'))."
    (Ctrl 'TxtStatusLine').Foreground = '#7CC0FF'
})
(Ctrl 'BtnGuideOpenSdkDir').Add_Click({
    $sdkDir = Join-Path $root 'nvidia-sdk\Streamline\bin\x64'
    New-Item -ItemType Directory -Force -Path $sdkDir | Out-Null
    Start-Process explorer.exe -ArgumentList "`"$sdkDir`"" | Out-Null
})
(Ctrl 'BtnGuideOpenSdkWeb').Add_Click({
    Start-Process 'https://github.com/NVIDIA-RTX/Streamline/releases' | Out-Null
})

# Folder shortcuts & Tools
(Ctrl 'BtnOpenLogs').Add_Click({
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    Start-Process explorer.exe -ArgumentList "`"$logDir`"" | Out-Null
})
(Ctrl 'BtnOpenCache').Add_Click({
    New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
    Start-Process explorer.exe -ArgumentList "`"$cacheDir`"" | Out-Null
})
(Ctrl 'BtnOpenSaves').Add_Click({
    New-Item -ItemType Directory -Force -Path $dataDir | Out-Null
    Start-Process explorer.exe -ArgumentList "`"$dataDir`"" | Out-Null
})
(Ctrl 'BtnOpenSettings').Add_Click({
    if (-not (Test-SafeLeaf $settingsFile)) { Save-AllSettings -Silent }
    Start-Process notepad.exe -ArgumentList "`"$settingsFile`"" | Out-Null
})

# Footer & Action buttons
(Ctrl 'BtnSave').Add_Click({ Save-AllSettings })
(Ctrl 'BtnResetDefault').Add_Click({
    Apply-ConfigToUi $Presets['balanced'].Values
    (Ctrl 'ChkAutoStart').IsChecked = $false
    (Ctrl 'ChkNoPrecompile').IsChecked = $false
    Save-AllSettings
})
(Ctrl 'BtnDryRun').Add_Click({ Invoke-GameScript -DryRun })
(Ctrl 'BtnFooterDryRun').Add_Click({ Invoke-GameScript -DryRun })
(Ctrl 'BtnPrecompile').Add_Click({ Invoke-GameScript -OnlyPrecompile })
(Ctrl 'BtnPlay').Add_Click({ Invoke-GameScript })

if ($HeadlessSmokeTest) {
    foreach ($p in $PresetOrder) {
        Apply-ConfigToUi $Presets[$p].Values
        $uiMatch = Find-MatchingPreset (Get-UiConfig)
        if ($uiMatch -ne $p) { throw "UI control round-trip failed for preset $p (got $uiMatch)" }
    }
    # Verify constraint guards: Series X disables DLSS/FG, and RT On disables FG
    Apply-ConfigToUi $Presets['series-x'].Values
    if ((Ctrl 'CmbDlssMode').IsEnabled) { throw 'Expected CmbDlssMode disabled for Series X' }
    if ((Ctrl 'CmbFrameGen').IsEnabled) { throw 'Expected CmbFrameGen disabled for Series X' }
    $rtCfg = [ordered]@{}
    foreach ($k in $Presets['balanced'].Values.Keys) { $rtCfg[$k] = $Presets['balanced'].Values[$k] }
    $rtCfg['VICTORY_RAY_TRACING'] = '1'
    Apply-ConfigToUi $rtCfg
    if ((Ctrl 'CmbFrameGen').IsEnabled) { throw 'Expected CmbFrameGen disabled when Ray Tracing is On' }
    if ((Ctrl 'TxtPresetBadge').Text -ne 'CUSTOM') { throw "Expected 'CUSTOM', got '$((Ctrl 'TxtPresetBadge').Text)'" }
    if ((Ctrl 'TxtDisplayGuardNote').Visibility -ne 'Visible') { throw 'Expected TxtDisplayGuardNote Visible when RT is On' }

    # Verify Setup Guide tab and readiness checks exist and execute cleanly
    (Ctrl 'MainTabs').SelectedItem = (Ctrl 'TabSetupGuide')
    if (-not (Ctrl 'BtnGuideInstallSdk') -or -not (Ctrl 'BtnBannerGuide') -or -not (Ctrl 'BtnGuideBuildBinary')) {
        throw 'Missing setup guide controls'
    }
    Set-UseFsrFallback
    if ((Get-ComboTag (Ctrl 'CmbDlssMode') '') -ne 'off') { throw 'Expected DLSS Off after Set-UseFsrFallback' }
    if ((Get-ComboTag (Ctrl 'CmbFrameGen') '') -ne '0') { throw 'Expected FrameGen Off after Set-UseFsrFallback' }
    (Ctrl 'TxtGameDir').Text = ''
    $missState = Refresh-ReadinessStatus
    if ($missState.GameReady) { throw 'Expected GameReady=false for empty TxtGameDir' }
    if ((Ctrl 'SetupAlertBar').Visibility -ne 'Visible') { throw 'Expected SetupAlertBar Visible when game folder is empty' }
    if ((Ctrl 'BtnBannerGame').Visibility -ne 'Visible') { throw 'Expected BtnBannerGame Visible when game folder is empty' }

    $window.Close()
    Write-Host "HEADLESS_SMOKE_OK presets=$($PresetOrder.Count) xaml=ok ui_controls=ok guards=ok setup_guide=ok settings=ok"
    exit 0
}

$null = $window.ShowDialog()
