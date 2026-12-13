import { useCallback, useEffect, useRef, useState } from 'react'
import { mediaApi } from './api/mediaApi'
import { HeaderBar } from './components/HeaderBar'
import { MetadataSection } from './components/MetadataSection'
import { QueueSection } from './components/QueueSection'
import { SettingsSection } from './components/SettingsSection'
import { SourceSection } from './components/SourceSection'
import type {
  AudioBitrate,
  AudioChannels,
  AudioFormat,
  ConversionMode,
  ConversionProgress,
  ConversionSettings,
  FrameRate,
  IncludeMetadataMap,
  MediaInfo,
  MediaMetadata,
  MediaSource,
  MediaToolStatus,
  MetadataIncludeField,
  PresetKey,
  QueueTask,
  SampleRate,
  VideoCodec,
  VideoContainer,
  VideoResolution
} from './types/media'
import {
  defaultOutputName,
  errorMessage,
  normalizeSettingsCompatibility,
  settingsLabel
} from './utils/format'

const STORAGE_KEY = 'prism-pop-settings-v1'

const DEFAULT_SETTINGS: ConversionSettings = {
  mode: 'video',
  resolution: '1080',
  videoCodec: 'h264',
  container: 'mp4',
  frameRate: 'source',
  audioFormat: 'mp3',
  bitrate: '320',
  sampleRate: '44100',
  channels: 'source'
}

const DEFAULT_METADATA: MediaMetadata = {
  title: '',
  artist: '',
  album: '',
  year: '',
  comment: '',
  track: ''
}

const DEFAULT_INCLUDE_METADATA: IncludeMetadataMap = {
  title: true,
  artist: true,
  album: true,
  year: true,
  comment: true,
  track: true,
  artwork: true
}

function isOneOf<T extends string>(val: unknown, allowed: readonly T[]): val is T {
  return typeof val === 'string' && (allowed as readonly string[]).includes(val)
}

interface StoredState {
  settings: ConversionSettings
  outputDirectory: string
  includeMetadata: IncludeMetadataMap
}

function loadStoredState(): Partial<StoredState> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as Record<string, unknown>
    const settings: ConversionSettings = normalizeSettingsCompatibility({
      mode: isOneOf(parsed.mode, ['video', 'audio'] as const)
        ? parsed.mode
        : DEFAULT_SETTINGS.mode,
      resolution: isOneOf(
        parsed.resolution,
        ['source', '2160', '1080', '720', '480', '360'] as const
      )
        ? (parsed.resolution as VideoResolution)
        : DEFAULT_SETTINGS.resolution,
      videoCodec: isOneOf(parsed.videoCodec, ['h264', 'hevc', 'av1'] as const)
        ? (parsed.videoCodec as VideoCodec)
        : DEFAULT_SETTINGS.videoCodec,
      container: isOneOf(parsed.container, ['mp4', 'mkv', 'webm', 'mov'] as const)
        ? (parsed.container as VideoContainer)
        : DEFAULT_SETTINGS.container,
      frameRate: isOneOf(parsed.frameRate, ['source', '60', '30', '24'] as const)
        ? (parsed.frameRate as FrameRate)
        : DEFAULT_SETTINGS.frameRate,
      audioFormat: isOneOf(
        parsed.audioFormat,
        ['mp3', 'm4a', 'flac', 'wav', 'opus'] as const
      )
        ? (parsed.audioFormat as AudioFormat)
        : DEFAULT_SETTINGS.audioFormat,
      bitrate: isOneOf(
        parsed.bitrate,
        ['source', '320', '256', '192', '128'] as const
      )
        ? (parsed.bitrate as AudioBitrate)
        : DEFAULT_SETTINGS.bitrate,
      sampleRate: isOneOf(
        parsed.sampleRate,
        ['source', '48000', '44100', '32000', '22050', '96000'] as const
      )
        ? (parsed.sampleRate as SampleRate)
        : DEFAULT_SETTINGS.sampleRate,
      channels: isOneOf(parsed.channels, ['source', '2', '1'] as const)
        ? (parsed.channels as AudioChannels)
        : DEFAULT_SETTINGS.channels
    })

    const includeMetadata: IncludeMetadataMap = { ...DEFAULT_INCLUDE_METADATA }
    if (parsed.includeMetadata && typeof parsed.includeMetadata === 'object') {
      const inc = parsed.includeMetadata as Record<string, unknown>
      for (const key of Object.keys(DEFAULT_INCLUDE_METADATA) as MetadataIncludeField[]) {
        if (typeof inc[key] === 'boolean') includeMetadata[key] = inc[key] as boolean
      }
    }

    return {
      settings,
      outputDirectory:
        typeof parsed.outputDirectory === 'string' ? parsed.outputDirectory : '',
      includeMetadata
    }
  } catch {
    try {
      localStorage.removeItem(STORAGE_KEY)
    } catch {
      // Ignore storage removal errors
    }
    return {}
  }
}

export function App() {
  const initial = useRef(loadStoredState())

  const [media, setMedia] = useState<MediaInfo | null>(null)
  const [source, setSource] = useState<MediaSource | null>(null)
  const [urlInput, setUrlInput] = useState('')
  const [loadingSource, setLoadingSource] = useState(false)
  const loadingSourceRef = useRef(false)
  const [draggingFile, setDraggingFile] = useState(false)

  const [outputDirectory, setOutputDirectory] = useState(
    initial.current.outputDirectory ?? ''
  )
  const [settings, setSettings] = useState<ConversionSettings>(
    initial.current.settings ?? DEFAULT_SETTINGS
  )
  const [preset, setPreset] = useState<PresetKey | ''>('balanced')
  const [outputName, setOutputName] = useState('metro_media_converted')

  const [metadata, setMetadata] = useState<MediaMetadata>(DEFAULT_METADATA)
  const [includeMetadata, setIncludeMetadata] = useState<IncludeMetadataMap>(
    initial.current.includeMetadata ?? DEFAULT_INCLUDE_METADATA
  )

  const [tasks, setTasks] = useState<QueueTask[]>([])
  const tasksRef = useRef<QueueTask[]>([])
  tasksRef.current = tasks

  const [running, setRunning] = useState(false)
  const runningRef = useRef(false)

  const [toolStatus, setToolStatus] = useState<MediaToolStatus | null>(null)
  const [toolCheckError, setToolCheckError] = useState(false)
  const [ytDlpUpdating, setYtDlpUpdating] = useState(false)
  const ytDlpUpdatingRef = useRef(false)

  const [statusMessage, setStatusMessage] = useState('準備中…')
  const [statusIsError, setStatusIsError] = useState(false)

  const setStatus = useCallback((message: string, isError = false) => {
    setStatusMessage(message)
    setStatusIsError(isError)
  }, [])

  useEffect(() => {
    try {
      const payload = {
        ...settings,
        outputDirectory,
        includeMetadata
      }
      localStorage.setItem(STORAGE_KEY, JSON.stringify(payload))
    } catch {
      // Ignore storage quota errors
    }
  }, [settings, outputDirectory, includeMetadata])

  const applyToolStatusMessage = useCallback(
    (status: MediaToolStatus) => {
      const missing = [
        !status.ffmpeg.available ? 'FFmpeg' : '',
        !status.ffprobe.available ? 'FFprobe' : '',
        !status.ytDlp.available ? 'yt-dlp' : ''
      ].filter(Boolean)

      if (missing.length === 0) {
        if (status.ytDlpUpdate.updateAvailable) {
          setStatus(
            `yt-dlp ${status.ytDlp.version} から ${status.ytDlpUpdate.latestVersion} へ更新できます。`
          )
        } else if (status.ytDlpUpdate.checked) {
          setStatus('FFmpeg、FFprobe、yt-dlp は最新です。')
        } else {
          setStatus('FFmpeg、FFprobe、yt-dlp を利用できます（最新バージョン未確認）。')
        }
      } else {
        const requiredMissing = missing.filter((t) => t !== 'yt-dlp')
        if (requiredMissing.length > 0) {
          setStatus(
            `${requiredMissing.join(' と ')} をインストールし、PATH に追加してください。`,
            true
          )
        } else {
          setStatus('URL のダウンロードには yt-dlp が必要です。')
        }
      }
    },
    [setStatus]
  )

  const performYtDlpUpdate = useCallback(async () => {
    if (ytDlpUpdatingRef.current) return
    if (
      tasksRef.current.some(
        (t) => t.status === 'running' && t.request.source.kind === 'url'
      )
    ) {
      setStatus('URLのダウンロードが終わってから yt-dlp を更新してください。')
      return
    }

    ytDlpUpdatingRef.current = true
    setYtDlpUpdating(true)
    setStatus('yt-dlp を確認して更新しています…')

    try {
      const result = await mediaApi.updateYtDlp()
      const nextStatus = await mediaApi.getToolStatus()
      setToolStatus(nextStatus)
      setToolCheckError(false)

      if (nextStatus.ytDlpUpdate.updateAvailable) {
        setStatus(
          `更新後も最新の ${nextStatus.ytDlpUpdate.latestVersion} ではありません。インストール元から更新してください。`
        )
      } else if (result.updated) {
        setStatus(`yt-dlp を ${result.version} に更新しました。`)
      } else if (nextStatus.ytDlpUpdate.checked) {
        setStatus(`yt-dlp ${result.version} は最新です。`)
      } else {
        setStatus('更新処理は完了しましたが、最新版を確認できませんでした。')
      }
    } catch (err) {
      setStatus(`yt-dlp の更新に失敗しました: ${errorMessage(err)}`, true)
    } finally {
      ytDlpUpdatingRef.current = false
      setYtDlpUpdating(false)
    }
  }, [setStatus])

  useEffect(() => {
    let active = true
    let cleanupProgress: (() => void) | undefined

    void mediaApi
      .onConversionProgress((progress: ConversionProgress) => {
        if (!active) return
        setTasks((prev) =>
          prev.map((task) => {
            if (task.id !== progress.taskId || task.status !== 'running') return task
            return {
              ...task,
              progress: progress.progress,
              stage: progress.stage ?? 'converting'
            }
          })
        )
      })
      .then((unlisten) => {
        if (active) cleanupProgress = unlisten
        else unlisten()
      })
      .catch(() => undefined)

    const init = async () => {
      if (!initial.current.outputDirectory?.trim()) {
        try {
          const defaultDir = await mediaApi.getDefaultOutputDirectory()
          if (active && defaultDir) setOutputDirectory(defaultDir)
        } catch {
          // Ignore outside Tauri runtime
        }
      }

      try {
        const status = await mediaApi.getToolStatus()
        if (!active) return
        setToolStatus(status)
        setToolCheckError(false)
        applyToolStatusMessage(status)
        if (status.ytDlp.available && status.ytDlpUpdate.updateAvailable) {
          await performYtDlpUpdate()
        }
      } catch (err) {
        if (!active) return
        setToolCheckError(true)
        setStatus(errorMessage(err), true)
      }
    }

    void init()

    return () => {
      active = false
      cleanupProgress?.()
    }
  }, [applyToolStatusMessage, performYtDlpUpdate, setStatus])

  const applyLoadedMedia = useCallback(
    (loaded: MediaInfo, nextSource: MediaSource) => {
      setMedia(loaded)
      setSource(nextSource)
      setMetadata({ ...loaded.tags })
      setOutputName(defaultOutputName(loaded.fileName).slice(0, 120))
      setSettings((prev) => {
        let mode = prev.mode
        const isSoundCloud =
          loaded.formatName.toUpperCase().includes('SOUNDCLOUD') ||
          (nextSource.kind === 'url' &&
            (() => {
              try {
                const host = new URL(nextSource.url).hostname.toLowerCase()
                return host === 'soundcloud.com' || host.endsWith('.soundcloud.com')
              } catch {
                return false
              }
            })())
        if (isSoundCloud && loaded.audio) {
          mode = 'audio'
        } else {
          if (mode === 'video' && !loaded.video && loaded.audio) mode = 'audio'
          if (mode === 'audio' && !loaded.audio && loaded.video) mode = 'video'
        }
        return { ...prev, mode }
      })
    },
    []
  )

  const loadLocalFile = useCallback(
    async (filePath: string, droppedMultiple = false) => {
      if (loadingSourceRef.current) return
      try {
        loadingSourceRef.current = true
        setLoadingSource(true)
        setStatus('メディア情報を読み込んでいます…')
        const probed = await mediaApi.probeMedia(filePath)
        applyLoadedMedia(probed, { kind: 'file', path: filePath })
        if (probed.video || probed.audio) {
          setStatus(
            droppedMultiple
              ? '複数ファイルがドロップされたため先頭の1件を読み込みました。変換設定を選んでキューに追加してください。'
              : 'ファイルを読み込みました。変換設定を選んでキューに追加してください。'
          )
        } else {
          setStatus('音声・動画ストリームが見つかりませんでした。', true)
        }
      } catch (err) {
        setMedia(null)
        setSource(null)
        setStatus(errorMessage(err), true)
      } finally {
        loadingSourceRef.current = false
        setLoadingSource(false)
      }
    },
    [applyLoadedMedia, setStatus]
  )

  useEffect(() => {
    let active = true
    let cleanupDrop: (() => void) | undefined

    void mediaApi
      .onFileDrop((payload) => {
        if (!active) return
        if (payload.type === 'enter' || payload.type === 'over') {
          setDraggingFile(true)
        } else if (payload.type === 'leave') {
          setDraggingFile(false)
        } else if (payload.type === 'drop') {
          setDraggingFile(false)
          const firstPath = payload.paths[0]
          if (firstPath) {
            void loadLocalFile(firstPath, payload.paths.length > 1)
          }
        }
      })
      .then((unlisten) => {
        if (active) cleanupDrop = unlisten
        else unlisten()
      })
      .catch(() => undefined)

    return () => {
      active = false
      cleanupDrop?.()
    }
  }, [loadLocalFile])

  const handleChooseFile = async () => {
    try {
      const filePath = await mediaApi.selectMediaFile()
      if (!filePath) return
      await loadLocalFile(filePath)
    } catch (err) {
      setStatus(errorMessage(err), true)
    }
  }

  const handleUrlInputChange = (value: string) => {
    setUrlInput(value)
    if (source?.kind === 'url' && source.url !== value.trim()) {
      setMedia(null)
      setSource(null)
    }
  }

  const handleLoadUrl = async () => {
    const trimmed = urlInput.trim()
    if (!trimmed) {
      setStatus('動画または音声の URL を入力してください。', true)
      return
    }
    try {
      loadingSourceRef.current = true
      setLoadingSource(true)
      setStatus('URL のメディア情報を読み込んでいます…')
      const probed = await mediaApi.probeMediaUrl(trimmed)
      applyLoadedMedia(probed, { kind: 'url', url: trimmed })
      setStatus('URL を読み込みました。出力設定を選んでキューに追加できます。')
    } catch (err) {
      setMedia(null)
      setSource(null)
      setStatus(errorMessage(err), true)
    } finally {
      loadingSourceRef.current = false
      setLoadingSource(false)
    }
  }

  const handleChooseOutputDirectory = async () => {
    try {
      const selected = await mediaApi.selectOutputDirectory(outputDirectory || undefined)
      if (!selected) return
      setOutputDirectory(selected)
      setStatus('保存先フォルダーを更新しました。')
    } catch (err) {
      setStatus(errorMessage(err), true)
    }
  }

  const handleOpenOutputDirectory = async () => {
    if (!outputDirectory) return
    try {
      await mediaApi.openPath(outputDirectory)
    } catch (err) {
      setStatus(errorMessage(err), true)
    }
  }

  const handleChangeMode = (mode: ConversionMode) => {
    if (media && mode === 'video' && !media.video) return
    if (media && mode === 'audio' && !media.audio) return
    setSettings((prev) => ({ ...prev, mode }))
    setPreset('')
  }

  const handleUpdateSettings = (patch: Partial<ConversionSettings>) => {
    setSettings((prev) => normalizeSettingsCompatibility({ ...prev, ...patch }))
    setPreset('')
  }

  const handleSelectPreset = (selected: PresetKey) => {
    setPreset(selected)
    setSettings((prev) => {
      let next: ConversionSettings
      if (selected === 'best') {
        next = {
          ...prev,
          resolution: 'source',
          videoCodec: 'hevc',
          container: 'mkv',
          audioFormat: 'flac',
          bitrate: '320',
          sampleRate: 'source'
        }
      } else if (selected === 'small') {
        next = {
          ...prev,
          resolution: '720',
          videoCodec: 'h264',
          container: 'mp4',
          audioFormat: 'mp3',
          bitrate: '128',
          sampleRate: '22050'
        }
      } else if (selected === 'archive') {
        next = {
          ...prev,
          mode: media && !media.audio && media.video ? 'video' : 'audio',
          audioFormat: 'flac',
          bitrate: 'source',
          sampleRate: 'source',
          channels: 'source'
        }
      } else {
        next = {
          ...prev,
          resolution: '1080',
          videoCodec: 'h264',
          container: 'mp4',
          audioFormat: 'm4a',
          bitrate: '320',
          sampleRate: '44100'
        }
      }
      return normalizeSettingsCompatibility(next)
    })
    setStatus('プリセットを適用しました。')
  }

  const handleResetSettings = () => {
    const mode: ConversionMode = media && !media.video && media.audio ? 'audio' : 'video'
    setSettings({ ...DEFAULT_SETTINGS, mode })
    setIncludeMetadata({ ...DEFAULT_INCLUDE_METADATA })
    setPreset('balanced')
    setStatus('変換設定を初期値に戻しました。')
  }

  const handleAddTask = () => {
    if (!media || !source || !outputDirectory) return
    if (settings.mode === 'video' && !media.video) {
      setStatus('このメディアには動画ストリームがありません。', true)
      return
    }
    if (settings.mode === 'audio' && !media.audio) {
      setStatus('このメディアには音声ストリームがありません。', true)
      return
    }

    const finalOutputName =
      outputName.trim().slice(0, 120) || defaultOutputName(media.fileName)
    const newTask: QueueTask = {
      id: crypto.randomUUID(),
      request: {
        source,
        outputDirectory,
        outputName: finalOutputName,
        settings: { ...settings },
        metadata: { ...metadata },
        includeMetadata: { ...includeMetadata }
      },
      sourceName: media.fileName,
      status: 'queued',
      progress: null
    }

    setTasks((prev) => [...prev, newTask])
    setStatus(`キューに追加しました: ${media.fileName} (${settingsLabel(settings)})`)
  }

  const handleStartQueue = async () => {
    if (runningRef.current) return
    if (
      ytDlpUpdatingRef.current &&
      tasksRef.current.some(
        (t) => t.status === 'queued' && t.request.source.kind === 'url'
      )
    ) {
      setStatus('yt-dlp の更新が終わってから URL タスクを開始してください。')
      return
    }

    runningRef.current = true
    setRunning(true)
    setStatus('キューの処理を開始しました。')

    try {
      while (true) {
        const nextTask = tasksRef.current.find((t) => t.status === 'queued')
        if (!nextTask) break

        const initialStage =
          nextTask.request.source.kind === 'url' ? 'downloading' : 'converting'

        setTasks((prev) =>
          prev.map((t) =>
            t.id === nextTask.id
              ? { ...t, status: 'running', progress: 0, stage: initialStage }
              : t
          )
        )

        try {
          const outcome = await mediaApi.convertMedia({
            ...nextTask.request,
            taskId: nextTask.id
          })

          if (outcome.status === 'cancelled') {
            setTasks((prev) =>
              prev.map((t) =>
                t.id === nextTask.id
                  ? { ...t, status: 'cancelled', progress: null }
                  : t
              )
            )
            setStatus(`変換をキャンセルしました: ${nextTask.sourceName}`)
          } else {
            setTasks((prev) => prev.filter((t) => t.id !== nextTask.id))
            setStatus(`変換が完了しました: ${outcome.outputPath}`)
          }
        } catch (err) {
          const msg = errorMessage(err)
          setTasks((prev) =>
            prev.map((t) =>
              t.id === nextTask.id ? { ...t, status: 'failed', error: msg } : t
            )
          )
          setStatus(`変換に失敗しました: ${msg}`, true)
        }
      }
    } finally {
      runningRef.current = false
      setRunning(false)
    }
  }

  const handleCancelTask = async (taskId: string) => {
    try {
      await mediaApi.cancelConversion(taskId)
      setStatus('キャンセルを要求しました…')
    } catch (err) {
      setStatus(errorMessage(err), true)
    }
  }

  const handleRemoveTask = (taskId: string) => {
    if (runningRef.current) return
    setTasks((prev) => prev.filter((t) => t.id !== taskId))
  }

  const handleClearQueue = () => {
    if (runningRef.current) return
    setTasks([])
    setStatus('キューをクリアしました。')
  }

  const handleRevealOutput = async (outputPath: string) => {
    try {
      await mediaApi.revealInFolder(outputPath)
    } catch (err) {
      setStatus(errorMessage(err), true)
    }
  }

  const canAddTask = Boolean(
    media &&
      source &&
      outputDirectory &&
      ((settings.mode === 'video' && media.video) ||
        (settings.mode === 'audio' && media.audio))
  )

  return (
    <div className="app-shell">
      <HeaderBar
        toolStatus={toolStatus}
        toolCheckError={toolCheckError}
        ytDlpUpdating={ytDlpUpdating}
        onUpdateYtDlp={() => void performYtDlpUpdate()}
      />

      <main className="main-layout">
        <div className="left-column">
          <SourceSection
            media={media}
            source={source}
            urlInput={urlInput}
            loadingSource={loadingSource}
            draggingFile={draggingFile}
            outputDirectory={outputDirectory}
            onUrlInputChange={handleUrlInputChange}
            onChooseFile={() => void handleChooseFile()}
            onLoadUrl={() => void handleLoadUrl()}
            onChooseOutputDirectory={() => void handleChooseOutputDirectory()}
            onOpenOutputDirectory={() => void handleOpenOutputDirectory()}
          />

          <SettingsSection
            media={media}
            settings={settings}
            preset={preset}
            outputName={outputName}
            canAddTask={canAddTask}
            onSelectPreset={handleSelectPreset}
            onChangeMode={handleChangeMode}
            onUpdateSettings={handleUpdateSettings}
            onChangeOutputName={setOutputName}
            onAddTask={handleAddTask}
            onReset={handleResetSettings}
          />

          <MetadataSection
            metadata={metadata}
            includeMetadata={includeMetadata}
            hasArtwork={media?.hasArtwork ?? false}
            settings={settings}
            onChangeMetadata={(field, value) =>
              setMetadata((prev) => ({ ...prev, [field]: value }))
            }
            onToggleInclude={(field, checked) =>
              setIncludeMetadata((prev) => ({ ...prev, [field]: checked }))
            }
          />
        </div>

        <aside className="right-column">
          <QueueSection
            tasks={tasks}
            running={running}
            onStartQueue={() => void handleStartQueue()}
            onClearQueue={handleClearQueue}
            onCancelTask={(id) => void handleCancelTask(id)}
            onRemoveTask={handleRemoveTask}
            onRevealOutput={(path) => void handleRevealOutput(path)}
          />
        </aside>
      </main>

      <footer className="status-bar">
        <span
          className={statusIsError ? 'status-text status-text--error' : 'status-text'}
          role="status"
        >
          {statusMessage}
        </span>
        <span className="status-hint">
          権利のあるメディアのみ利用してください（プレイリストは先頭1件のみ取得）
        </span>
      </footer>
    </div>
  )
}
