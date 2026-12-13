import type { ConversionSettings, MediaInfo, QueueTask } from '../types/media'

export function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return 'サイズ不明'
  if (bytes === 0) return '情報なし'
  const units = ['B', 'KB', 'MB', 'GB', 'TB']
  let value = bytes
  let unitIndex = 0
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024
    unitIndex += 1
  }
  return `${value.toFixed(unitIndex === 0 ? 0 : 1)} ${units[unitIndex]}`
}

export function humanDuration(seconds: number | undefined): string {
  if (seconds === undefined || !Number.isFinite(seconds) || seconds < 0) return '時間不明'
  const totalSeconds = Math.floor(seconds)
  const hours = Math.floor(totalSeconds / 3600)
  const minutes = Math.floor((totalSeconds % 3600) / 60)
  const remainder = totalSeconds % 60
  return [hours, minutes, remainder].map((part) => String(part).padStart(2, '0')).join(':')
}

export function streamLabel(media: MediaInfo): string {
  const parts: string[] = []
  if (media.video) {
    parts.push(
      media.video.width && media.video.height
        ? `${media.video.width} × ${media.video.height}`
        : '動画'
    )
  }
  if (media.audio) {
    parts.push(
      media.audio.channels
        ? `${media.audio.codec.toUpperCase()} / ${media.audio.channels}ch`
        : media.audio.codec.toUpperCase()
    )
  }
  return parts.length ? parts.join(' | ') : 'ストリーム情報なし'
}

export function defaultOutputName(fileName: string): string {
  const lastDot = fileName.lastIndexOf('.')
  return lastDot > 0 ? fileName.slice(0, lastDot) : fileName
}

export function settingsLabel(settings: ConversionSettings): string {
  if (settings.mode === 'audio') {
    return `${settings.audioFormat.toUpperCase()} 音声`
  }
  return `${settings.container.toUpperCase()} / ${settings.videoCodec.toUpperCase()}`
}

export function taskStatusLabel(task: QueueTask): string {
  if (task.status === 'queued') return '待機中'
  if (task.status === 'running') {
    const label = task.stage === 'downloading' ? 'ダウンロード中' : '変換中'
    return task.progress === null ? `${label}…` : `${label} ${task.progress}%`
  }
  if (task.status === 'completed') return '完了'
  if (task.status === 'cancelled') return 'キャンセル'
  return '失敗'
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message
  return String(error)
}

export function normalizeSettingsCompatibility(settings: ConversionSettings): ConversionSettings {
  const next = { ...settings }
  if (next.container === 'webm' && next.videoCodec !== 'av1') {
    next.videoCodec = 'av1'
  }
  if (next.container === 'mov' && next.videoCodec === 'av1') {
    next.videoCodec = 'h264'
  }
  if ((next.audioFormat === 'mp3' || next.audioFormat === 'opus') && next.sampleRate === '96000') {
    next.sampleRate = '48000'
  }
  return next
}
