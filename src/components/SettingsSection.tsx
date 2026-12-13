import type {
  AudioBitrate,
  AudioChannels,
  AudioFormat,
  ConversionMode,
  ConversionSettings,
  FrameRate,
  MediaInfo,
  PresetKey,
  SampleRate,
  VideoCodec,
  VideoContainer,
  VideoResolution
} from '../types/media'

interface SettingsSectionProps {
  media: MediaInfo | null
  settings: ConversionSettings
  preset: PresetKey | ''
  outputName: string
  canAddTask: boolean
  onSelectPreset: (preset: PresetKey) => void
  onChangeMode: (mode: ConversionMode) => void
  onUpdateSettings: (patch: Partial<ConversionSettings>) => void
  onChangeOutputName: (name: string) => void
  onAddTask: () => void
  onReset: () => void
}

export function SettingsSection({
  media,
  settings,
  preset,
  outputName,
  canAddTask,
  onSelectPreset,
  onChangeMode,
  onUpdateSettings,
  onChangeOutputName,
  onAddTask,
  onReset
}: SettingsSectionProps) {
  const hasVideo = media ? Boolean(media.video) : true
  const hasAudio = media ? Boolean(media.audio) : true
  const isLosslessAudio = settings.audioFormat === 'flac' || settings.audioFormat === 'wav'
  const isLimitedSampleRate = settings.audioFormat === 'mp3' || settings.audioFormat === 'opus'

  return (
    <section className="box">
      <div className="box-header">
        <h2>2. 出力・変換設定</h2>
        <div className="preset-inline">
          <label htmlFor="presetSelect">プリセット:</label>
          <select
            id="presetSelect"
            value={preset}
            onChange={(e) => {
              if (e.target.value) onSelectPreset(e.target.value as PresetKey)
            }}
          >
            <option value="">カスタム</option>
            <option value="balanced">バランス（標準）</option>
            <option value="best">高品質</option>
            <option value="small">省容量</option>
            <option value="archive">アーカイブ（可逆音声）</option>
          </select>
        </div>
      </div>

      <div className="mode-tabs" role="tablist" aria-label="変換モード">
        <button
          type="button"
          role="tab"
          aria-selected={settings.mode === 'video'}
          className={`mode-tab ${settings.mode === 'video' ? 'active' : ''}`}
          disabled={!hasVideo}
          onClick={() => onChangeMode('video')}
        >
          動画出力
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={settings.mode === 'audio'}
          className={`mode-tab ${settings.mode === 'audio' ? 'active' : ''}`}
          disabled={!hasAudio}
          onClick={() => onChangeMode('audio')}
        >
          音声出力
        </button>
      </div>

      {settings.mode === 'video' ? (
        <div className="grid-2">
          <div className="form-row">
            <label className="form-label" htmlFor="resolutionSelect">
              動画解像度
            </label>
            <select
              id="resolutionSelect"
              value={settings.resolution}
              onChange={(e) =>
                onUpdateSettings({ resolution: e.target.value as VideoResolution })
              }
            >
              <option value="2160">2160p (4K)</option>
              <option value="1080">1080p (Full HD)</option>
              <option value="720">720p (HD)</option>
              <option value="480">480p (SD)</option>
              <option value="360">360p</option>
              <option value="source">元の解像度</option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="videoCodecSelect">
              映像コーデック
            </label>
            <select
              id="videoCodecSelect"
              value={settings.videoCodec}
              onChange={(e) => onUpdateSettings({ videoCodec: e.target.value as VideoCodec })}
            >
              <option value="h264" disabled={settings.container === 'webm'}>
                H.264 / AVC
              </option>
              <option value="hevc" disabled={settings.container === 'webm'}>
                H.265 / HEVC
              </option>
              <option value="av1" disabled={settings.container === 'mov'}>
                AV1
              </option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="containerSelect">
              コンテナ形式
            </label>
            <select
              id="containerSelect"
              value={settings.container}
              onChange={(e) =>
                onUpdateSettings({ container: e.target.value as VideoContainer })
              }
            >
              <option value="mp4">MP4</option>
              <option value="mkv">MKV</option>
              <option value="webm">WebM (AV1のみ)</option>
              <option value="mov">MOV</option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="frameRateSelect">
              フレームレート
            </label>
            <select
              id="frameRateSelect"
              value={settings.frameRate}
              onChange={(e) => onUpdateSettings({ frameRate: e.target.value as FrameRate })}
            >
              <option value="source">元のフレームレート</option>
              <option value="60">60 fps</option>
              <option value="30">30 fps</option>
              <option value="24">24 fps</option>
            </select>
          </div>
        </div>
      ) : (
        <div className="grid-2">
          <div className="form-row">
            <label className="form-label" htmlFor="audioFormatSelect">
              音声フォーマット
            </label>
            <select
              id="audioFormatSelect"
              value={settings.audioFormat}
              onChange={(e) =>
                onUpdateSettings({ audioFormat: e.target.value as AudioFormat })
              }
            >
              <option value="mp3">MP3</option>
              <option value="m4a">AAC / M4A</option>
              <option value="flac">FLAC</option>
              <option value="wav">WAV</option>
              <option value="opus">Opus</option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="bitrateSelect">
              ビットレート
            </label>
            <select
              id="bitrateSelect"
              value={settings.bitrate}
              disabled={isLosslessAudio}
              onChange={(e) => onUpdateSettings({ bitrate: e.target.value as AudioBitrate })}
            >
              <option value="320">320 kbps</option>
              <option value="256">256 kbps</option>
              <option value="192">192 kbps</option>
              <option value="128">128 kbps</option>
              <option value="source">元の値（不明なら自動）</option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="sampleRateSelect">
              サンプリングレート
            </label>
            <select
              id="sampleRateSelect"
              value={settings.sampleRate}
              onChange={(e) =>
                onUpdateSettings({ sampleRate: e.target.value as SampleRate })
              }
            >
              <option value="source">自動（元の値を維持）</option>
              <option value="48000">48,000 Hz</option>
              <option value="44100">44,100 Hz</option>
              <option value="32000">32,000 Hz</option>
              <option value="22050">22,050 Hz</option>
              <option value="96000" disabled={isLimitedSampleRate}>
                96,000 Hz
              </option>
            </select>
          </div>

          <div className="form-row">
            <label className="form-label" htmlFor="channelsSelect">
              チャンネル
            </label>
            <select
              id="channelsSelect"
              value={settings.channels}
              onChange={(e) =>
                onUpdateSettings({ channels: e.target.value as AudioChannels })
              }
            >
              <option value="source">元のチャンネル</option>
              <option value="2">ステレオ (2ch)</option>
              <option value="1">モノラル (1ch)</option>
            </select>
          </div>
        </div>
      )}

      <div className="form-row">
        <label className="form-label" htmlFor="outputNameInput">
          出力ファイル名（拡張子なし）
        </label>
        <input
          id="outputNameInput"
          type="text"
          maxLength={120}
          value={outputName}
          onChange={(e) => onChangeOutputName(e.target.value)}
        />
      </div>

      <div className="action-bar">
        <button
          type="button"
          className="btn btn-primary"
          disabled={!canAddTask}
          onClick={onAddTask}
        >
          キューに追加
        </button>
        <button type="button" className="btn" onClick={onReset}>
          設定をリセット
        </button>
      </div>
    </section>
  )
}
