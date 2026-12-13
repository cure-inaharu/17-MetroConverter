import type {
  ConversionSettings,
  IncludeMetadataMap,
  MediaMetadata,
  MetadataField,
  MetadataIncludeField
} from '../types/media'

interface MetadataSectionProps {
  metadata: MediaMetadata
  includeMetadata: IncludeMetadataMap
  hasArtwork: boolean
  settings: ConversionSettings
  onChangeMetadata: (field: MetadataField, value: string) => void
  onToggleInclude: (field: MetadataIncludeField, checked: boolean) => void
}

const METADATA_FIELDS: Array<{
  field: MetadataField
  label: string
  maxLength: number
  wide?: boolean
}> = [
  { field: 'title', label: 'タイトル', maxLength: 500 },
  { field: 'artist', label: 'アーティスト', maxLength: 500 },
  { field: 'album', label: 'アルバム', maxLength: 500 },
  { field: 'year', label: '年・日付', maxLength: 10 },
  { field: 'track', label: 'トラック番号', maxLength: 20 },
  { field: 'comment', label: 'コメント', maxLength: 500, wide: true }
]

export function MetadataSection({
  metadata,
  includeMetadata,
  hasArtwork,
  settings,
  onChangeMetadata,
  onToggleInclude
}: MetadataSectionProps) {
  const previewDetails = [
    metadata.artist.trim(),
    metadata.album.trim(),
    metadata.year.trim()
  ].filter(Boolean)

  const artworkSupported =
    settings.mode === 'audio'
      ? settings.audioFormat === 'mp3' ||
        settings.audioFormat === 'm4a' ||
        settings.audioFormat === 'flac'
      : settings.container === 'mp4' ||
        settings.container === 'mkv' ||
        settings.container === 'mov'

  const headerNote = !artworkSupported
    ? '現在の出力形式ではジャケット埋め込み非対応（MP3 / M4A / FLAC / MP4 / MKV / MOVで有効）'
    : hasArtwork
      ? 'ジャケット・サムネイルを検出済み（歌詞埋め込みは未対応）'
      : 'YouTubeはサムネイル、SoundCloudはジャケットを自動埋め込み'

  return (
    <section className="box">
      <div className="box-header">
        <h2 className="section-heading">
          <span className="step-orb" aria-hidden="true">
            3
          </span>
          <span>メタデータ</span>
        </h2>
        <span className="muted-note">{headerNote}</span>
      </div>

      <div className="meta-preview-line">
        <strong>{metadata.title.trim() || 'タイトル未設定'}</strong>
        <span>{previewDetails.join(' / ') || 'アーティスト・アルバム・年'}</span>
      </div>

      <div className="checkbox-row">
        {METADATA_FIELDS.map(({ field, label }) => (
          <label key={field} className="checkbox-item">
            <input
              type="checkbox"
              checked={includeMetadata[field]}
              onChange={(e) => onToggleInclude(field, e.target.checked)}
            />
            <span>{label}</span>
          </label>
        ))}
        <label className="checkbox-item">
          <input
            type="checkbox"
            checked={includeMetadata.artwork}
            onChange={(e) => onToggleInclude('artwork', e.target.checked)}
          />
          <span>ジャケット</span>
        </label>
      </div>

      <div className="grid-2">
        {METADATA_FIELDS.map(({ field, label, maxLength, wide }) => (
          <div key={field} className={`form-row ${wide ? 'span-2' : ''}`}>
            <label className="form-label" htmlFor={`meta-${field}`}>
              {label}
            </label>
            <input
              id={`meta-${field}`}
              type="text"
              maxLength={maxLength}
              disabled={!includeMetadata[field]}
              value={metadata[field]}
              onChange={(e) => onChangeMetadata(field, e.target.value)}
            />
          </div>
        ))}
      </div>
    </section>
  )
}
