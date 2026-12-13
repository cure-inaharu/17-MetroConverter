import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import type {
  ConversionOutcome,
  ConversionProgress,
  ConversionRequest,
  FileDragDropPayload,
  MediaApi,
  MediaInfo,
  MediaToolStatus,
  YtDlpUpdateResult
} from '../types/media'

export const mediaApi: MediaApi = {
  selectMediaFile: () => invoke<string | null>('select_media_file'),
  selectOutputDirectory: (currentDirectory?: string) =>
    invoke<string | null>('select_output_directory', {
      currentDirectory: currentDirectory ?? null
    }),
  getDefaultOutputDirectory: () => invoke<string>('get_default_output_directory'),
  getToolStatus: () => invoke<MediaToolStatus>('get_tool_status'),
  updateYtDlp: () => invoke<YtDlpUpdateResult>('update_yt_dlp'),
  probeMedia: (filePath: string) => invoke<MediaInfo>('probe_media', { filePath }),
  probeMediaUrl: (url: string) => invoke<MediaInfo>('probe_media_url', { url }),
  convertMedia: (request: ConversionRequest) =>
    invoke<ConversionOutcome>('convert_media', { request }),
  cancelConversion: (taskId: string) => invoke<boolean>('cancel_conversion', { taskId }),
  openPath: (filePath: string) => invoke<void>('open_path', { filePath }),
  revealInFolder: (filePath: string) => invoke<void>('reveal_in_folder', { filePath }),
  onConversionProgress: async (listener: (progress: ConversionProgress) => void) => {
    const unlisten = await listen<ConversionProgress>('media:progress', (event) => {
      listener(event.payload)
    })
    return () => {
      unlisten()
    }
  },
  onFileDrop: async (listener: (payload: FileDragDropPayload) => void) => {
    const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
      const { payload } = event
      if (payload.type === 'enter' || payload.type === 'over') {
        listener({ type: payload.type })
      } else if (payload.type === 'drop') {
        listener({ type: 'drop', paths: payload.paths })
      } else {
        listener({ type: 'leave' })
      }
    })
    return () => {
      unlisten()
    }
  }
}
