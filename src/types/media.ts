export type ConversionMode = 'video' | 'audio'
export type VideoResolution = 'source' | '2160' | '1080' | '720' | '480' | '360'
export type VideoCodec = 'h264' | 'hevc' | 'av1'
export type VideoContainer = 'mp4' | 'mkv' | 'webm' | 'mov'
export type FrameRate = 'source' | '60' | '30' | '24'
export type AudioFormat = 'mp3' | 'm4a' | 'flac' | 'wav' | 'opus'
export type AudioBitrate = 'source' | '320' | '256' | '192' | '128'
export type SampleRate = 'source' | '48000' | '44100' | '32000' | '22050' | '96000'
export type AudioChannels = 'source' | '2' | '1'
export type PresetKey = 'balanced' | 'best' | 'small' | 'archive'

export type MetadataField = 'title' | 'artist' | 'album' | 'year' | 'comment' | 'track'
export type MetadataIncludeField = MetadataField | 'artwork'

export interface MediaMetadata {
  title: string
  artist: string
  album: string
  year: string
  comment: string
  track: string
}

export type IncludeMetadataMap = Record<MetadataIncludeField, boolean>

export interface MediaStreamSummary {
  codec: string
  width?: number
  height?: number
  frameRate?: number
  sampleRate?: number
  channels?: number
  bitRate?: number
}

export interface MediaInfo {
  filePath?: string
  fileName: string
  fileSize: number
  durationSeconds?: number
  formatName: string
  tags: MediaMetadata
  video?: MediaStreamSummary
  audio?: MediaStreamSummary
  hasArtwork: boolean
}

export interface ConversionSettings {
  mode: ConversionMode
  resolution: VideoResolution
  videoCodec: VideoCodec
  container: VideoContainer
  frameRate: FrameRate
  audioFormat: AudioFormat
  bitrate: AudioBitrate
  sampleRate: SampleRate
  channels: AudioChannels
}

export type MediaSource = { kind: 'file'; path: string } | { kind: 'url'; url: string }

export interface ConversionRequest {
  taskId: string
  source: MediaSource
  outputDirectory: string
  outputName: string
  settings: ConversionSettings
  metadata: MediaMetadata
  includeMetadata: IncludeMetadataMap
}

export interface ConversionProgress {
  taskId: string
  progress: number | null
  stage?: 'downloading' | 'converting'
}

export type FileDragDropPayload =
  | { type: 'enter' | 'over' }
  | { type: 'leave' }
  | { type: 'drop'; paths: string[] }

export type ConversionOutcome =
  | { status: 'completed'; outputPath: string }
  | { status: 'cancelled' }

export interface ToolInfo {
  available: boolean
  version: string
}

export interface YtDlpUpdateInfo {
  latestVersion: string
  updateAvailable: boolean
  checked: boolean
}

export interface YtDlpUpdateResult {
  version: string
  updated: boolean
}

export interface MediaToolStatus {
  ffmpeg: ToolInfo
  ffprobe: ToolInfo
  ytDlp: ToolInfo
  ytDlpUpdate: YtDlpUpdateInfo
}

export type QueueStatus = 'queued' | 'running' | 'completed' | 'failed' | 'cancelled'

export interface QueueTask {
  id: string
  request: Omit<ConversionRequest, 'taskId'>
  sourceName: string
  status: QueueStatus
  progress: number | null
  stage?: 'downloading' | 'converting'
  outputPath?: string
  error?: string
}

export interface MediaApi {
  selectMediaFile(): Promise<string | null>
  selectOutputDirectory(currentDirectory?: string): Promise<string | null>
  getDefaultOutputDirectory(): Promise<string>
  getToolStatus(): Promise<MediaToolStatus>
  updateYtDlp(): Promise<YtDlpUpdateResult>
  probeMedia(filePath: string): Promise<MediaInfo>
  probeMediaUrl(url: string): Promise<MediaInfo>
  convertMedia(request: ConversionRequest): Promise<ConversionOutcome>
  cancelConversion(taskId: string): Promise<boolean>
  openPath(filePath: string): Promise<void>
  revealInFolder(filePath: string): Promise<void>
  onConversionProgress(listener: (progress: ConversionProgress) => void): Promise<() => void>
  onFileDrop(listener: (payload: FileDragDropPayload) => void): Promise<() => void>
}
