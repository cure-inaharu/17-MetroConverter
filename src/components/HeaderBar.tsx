import type { MediaToolStatus } from '../types/media'

interface HeaderBarProps {
  toolStatus: MediaToolStatus | null
  toolCheckError: boolean
  ytDlpUpdating: boolean
  onUpdateYtDlp: () => void
}

export function HeaderBar({
  toolStatus,
  toolCheckError,
  ytDlpUpdating,
  onUpdateYtDlp
}: HeaderBarProps) {
  let badgeText = 'メディアツールを確認中…'
  let badgeState: 'pending' | 'ready' | 'warning' = 'pending'
  let badgeTitle = ''

  if (toolCheckError) {
    badgeText = 'メディアツールを確認できません'
    badgeState = 'warning'
  } else if (toolStatus) {
    const missing = [
      !toolStatus.ffmpeg.available ? 'FFmpeg' : '',
      !toolStatus.ffprobe.available ? 'FFprobe' : '',
      !toolStatus.ytDlp.available ? 'yt-dlp' : ''
    ].filter(Boolean)

    if (missing.length === 0) {
      const ver = toolStatus.ytDlp.version.trim()
      badgeText = `FFmpeg / FFprobe / yt-dlp${ver ? ` (${ver})` : ''} 利用可能`
      badgeState = 'ready'
      badgeTitle = [
        `FFmpeg: ${toolStatus.ffmpeg.version || '不明'}`,
        `FFprobe: ${toolStatus.ffprobe.version || '不明'}`,
        `yt-dlp: ${ver || '不明'}`,
        toolStatus.ytDlpUpdate.checked
          ? `最新 yt-dlp: ${toolStatus.ytDlpUpdate.latestVersion}`
          : '最新バージョン未確認'
      ].join('\n')
    } else {
      badgeText = `未検出: ${missing.join(' / ')}`
      badgeState = 'warning'
    }
  }

  const showUpdateButton = Boolean(toolStatus?.ytDlp.available) || ytDlpUpdating
  const updateLabel = ytDlpUpdating
    ? '更新中…'
    : toolStatus?.ytDlpUpdate.updateAvailable
      ? 'yt-dlpを更新'
      : '更新確認'

  return (
    <header className="app-header">
      <div className="app-title-group">
        <h1 className="app-title">17-MetroConverter</h1>
      </div>
      <div className="header-tools">
        <span className={`tool-badge tool-badge--${badgeState}`} title={badgeTitle} role="status">
          {badgeText}
        </span>
        {showUpdateButton && (
          <button
            type="button"
            className="btn btn-sm"
            disabled={ytDlpUpdating}
            onClick={onUpdateYtDlp}
          >
            {updateLabel}
          </button>
        )}
      </div>
    </header>
  )
}
