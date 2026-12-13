import type { QueueTask } from '../types/media'
import { settingsLabel, taskStatusLabel } from '../utils/format'

interface QueueSectionProps {
  tasks: QueueTask[]
  running: boolean
  onStartQueue: () => void
  onClearQueue: () => void
  onCancelTask: (taskId: string) => void
  onRemoveTask: (taskId: string) => void
  onRevealOutput: (outputPath: string) => void
}

export function QueueSection({
  tasks,
  running,
  onStartQueue,
  onClearQueue,
  onCancelTask,
  onRemoveTask,
  onRevealOutput
}: QueueSectionProps) {
  const hasQueued = tasks.some((t) => t.status === 'queued')

  return (
    <section className="box queue-box">
      <div className="box-header">
        <h2 className="section-heading">
          <span className="step-orb step-orb--lime" aria-hidden="true">
            4
          </span>
          <span>タスクキュー</span>
        </h2>
        <span className="count-badge">{tasks.length} 件</span>
      </div>

      <div className="action-bar">
        <button
          type="button"
          className="btn btn-lime"
          disabled={running || !hasQueued}
          onClick={onStartQueue}
        >
          変換を開始
        </button>
        <button
          type="button"
          className="btn"
          disabled={running || tasks.length === 0}
          onClick={onClearQueue}
        >
          すべてクリア
        </button>
      </div>

      {tasks.length === 0 ? (
        <div className="queue-empty">
          キューは空です。入力ソースを読み込んで「キューに追加」を押してください。
        </div>
      ) : (
        <ul className="queue-list" aria-live="polite">
          {tasks.map((task) => (
            <li key={task.id} className={`queue-item queue-item--${task.status}`}>
              <div className="queue-item-head">
                <strong className="queue-title" title={task.sourceName}>
                  {task.sourceName}
                </strong>
                <span className="queue-status">{taskStatusLabel(task)}</span>
              </div>

              <div className="queue-meta">
                {settingsLabel(task.request.settings)} → {task.request.outputName}
              </div>

              {(task.status === 'running' || task.status === 'queued') && (
                <progress
                  className="queue-progress"
                  max={100}
                  value={task.progress ?? 0}
                  aria-label="変換の進捗"
                />
              )}

              {task.error && <div className="queue-error">{task.error}</div>}

              <div className="queue-actions">
                {task.status === 'running' && (
                  <button
                    type="button"
                    className="btn btn-sm btn-danger"
                    onClick={() => onCancelTask(task.id)}
                  >
                    キャンセル
                  </button>
                )}
                {task.status === 'completed' && task.outputPath && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onRevealOutput(task.outputPath!)}
                  >
                    出力を表示
                  </button>
                )}
                {task.status !== 'running' && !running && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => onRemoveTask(task.id)}
                  >
                    削除
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
