import type { MediaInfo, MediaSource } from '../types/media'
import { humanBytes, humanDuration, streamLabel } from '../utils/format'
import { SpeakerEmblem } from './MetroArtwork'

interface SourceSectionProps {
  media: MediaInfo | null
  source: MediaSource | null
  urlInput: string
  loadingSource: boolean
  draggingFile: boolean
  outputDirectory: string
  openFolderOnComplete: boolean
  onUrlInputChange: (value: string) => void
  onChooseFile: () => void
  onLoadUrl: () => void
  onChooseOutputDirectory: () => void
  onOpenOutputDirectory: () => void
  onToggleOpenFolderOnComplete: (checked: boolean) => void
}

export function SourceSection({
  media,
  source,
  urlInput,
  loadingSource,
  draggingFile,
  outputDirectory,
  openFolderOnComplete,
  onUrlInputChange,
  onChooseFile,
  onLoadUrl,
  onChooseOutputDirectory,
  onOpenOutputDirectory,
  onToggleOpenFolderOnComplete
}: SourceSectionProps) {
  return (
    <section className={draggingFile ? 'box box--dragging' : 'box'}>
      <div className="box-header">
        <h2 className="section-heading">
          <span className="step-orb" aria-hidden="true">
            1
          </span>
          <span>入力ソース / 保存先</span>
        </h2>
        <span className="muted-note">
          {draggingFile
            ? 'ここにドロップしてファイルを読み込みます'
            : 'ファイルのドラッグ＆ドロップに対応'}
        </span>
      </div>

      <div className="form-row">
        <label className="form-label">ローカルファイル</label>
        <div className={draggingFile ? 'drop-zone drop-zone--active' : 'drop-zone'}>
          <div className="drop-zone-hero">
            <SpeakerEmblem />
            <div className="drop-zone-hint">
              {draggingFile
                ? 'ここにドロップしてファイルを読み込みます'
                : 'ここに動画・音声ファイルをドラッグ＆ドロップ'}
            </div>
          </div>
          <div className="inline-group">
            <input
              type="text"
              readOnly
              value={source?.kind === 'file' ? source.path : ''}
              title={source?.kind === 'file' ? source.path : ''}
              placeholder="ファイル未選択"
            />
            <button
              type="button"
              className="btn"
              disabled={loadingSource}
              onClick={onChooseFile}
            >
              ファイルを選択
            </button>
          </div>
        </div>
      </div>

      <div className="form-row">
        <label className="form-label" htmlFor="mediaUrlInput">
          動画・音声 URL (yt-dlp)
        </label>
        <div className="inline-group">
          <input
            id="mediaUrlInput"
            type="url"
            value={urlInput}
            placeholder="https://www.youtube.com/watch?v=..."
            onChange={(e) => onUrlInputChange(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') onLoadUrl()
            }}
          />
          <button
            type="button"
            className="btn"
            disabled={loadingSource || !urlInput.trim()}
            onClick={onLoadUrl}
          >
            {loadingSource ? '読込中…' : 'URLを読み込む'}
          </button>
        </div>
      </div>

      {media && (
        <div className="media-info-box" aria-live="polite">
          <div className="media-info-title">
            <strong>{media.fileName}</strong>
            <span className="muted-tag">
              {source?.kind === 'url' ? 'URL (yt-dlp)' : 'ローカルファイル'}
            </span>
          </div>
          <dl className="summary-grid">
            <div>
              <dt>長さ</dt>
              <dd>{humanDuration(media.durationSeconds)}</dd>
            </div>
            <div>
              <dt>サイズ</dt>
              <dd>{humanBytes(media.fileSize)}</dd>
            </div>
            <div>
              <dt>形式</dt>
              <dd>{media.formatName.toUpperCase()}</dd>
            </div>
            <div>
              <dt>ストリーム</dt>
              <dd>{streamLabel(media)}</dd>
            </div>
          </dl>
        </div>
      )}

      <div className="form-row">
        <label className="form-label" htmlFor="outputDirectoryInput">
          保存先フォルダー
        </label>
        <div className="inline-group">
          <input
            id="outputDirectoryInput"
            type="text"
            readOnly
            value={outputDirectory}
            title={outputDirectory}
            placeholder="保存先未選択"
          />
          <button type="button" className="btn" onClick={onChooseOutputDirectory}>
            変更
          </button>
          <button
            type="button"
            className="btn"
            disabled={!outputDirectory}
            onClick={onOpenOutputDirectory}
          >
            開く
          </button>
        </div>
        <div className="checkbox-row checkbox-row--inline">
          <label className="checkbox-item">
            <input
              type="checkbox"
              checked={openFolderOnComplete}
              onChange={(e) => onToggleOpenFolderOnComplete(e.target.checked)}
            />
            <span>完了時に保存先フォルダーを開く</span>
          </label>
        </div>
      </div>
    </section>
  )
}
