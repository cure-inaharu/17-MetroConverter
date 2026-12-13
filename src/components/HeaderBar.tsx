import type { MediaToolStatus } from '../types/media'
import { HeroBannerArtwork, LogoCloudMark } from './MetroArtwork'

export function HeaderBar() {
  return (
    <header className="app-header">
      <div className="header-hero-banner">
        <HeroBannerArtwork />
        <div className="header-hero-content">
          <div className="hero-headline">
            <LogoCloudMark />
            <h1 className="hero-title">17-MetroConverter</h1>
          </div>
        </div>
      </div>
    </header>
  )
}

interface FooterToolStatusProps {
  toolStatus: MediaToolStatus | null
  toolCheckError: boolean
  ytDlpUpdating: boolean
  onUpdateYtDlp: () => void
}

export function FooterToolStatus({
  toolStatus,
  toolCheckError,
  ytDlpUpdating,
  onUpdateYtDlp
}: FooterToolStatusProps) {
  let badgeText = 'ツール確認中…'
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
    <div className="footer-tools">
      <span
        className={`tool-badge tool-badge--${badgeState}`}
        title={badgeTitle}
        role="status"
      >
        <span className="tool-badge-orb" aria-hidden="true" />
        <span className="tool-badge-text">{badgeText}</span>
      </span>
      {showUpdateButton && (
        <button
          type="button"
          className="btn-footer-subtle"
          disabled={ytDlpUpdating}
          onClick={onUpdateYtDlp}
        >
          {updateLabel}
        </button>
      )}
    </div>
  )
}
