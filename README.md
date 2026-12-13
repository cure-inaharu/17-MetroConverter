# 17-MetroConverter

macOS、Windows、Linux 向けの動画・音声ダウンロード／変換用 **Tauri v2** デスクトップアプリ（プロトタイプ版）です。フロントエンドは **React + TypeScript (Vite)**、バックエンドは **Rust**、メディア解析と変換は **FFprobe / FFmpeg**、URL からの取得は **yt-dlp** で行います。

## 対応機能

- ローカル動画・音声ファイルの選択とメディア情報の読み込み
- yt-dlp が対応する動画・音声 URL の情報取得とダウンロード（プレイリストは先頭の1件）
- 起動時に yt-dlp の最新版を確認し、更新があれば自動更新
- 動画を MP4 / MKV / WebM / MOV に変換（H.264 / H.265 / AV1、解像度、フレームレートを指定）
- 音声を MP3 / M4A / FLAC / WAV / Opus に変換（ビットレート、サンプリングレート、チャンネル数を指定）
- タイトル、アーティスト、アルバム、年、トラック番号、コメントの編集と埋め込み
- 出力先の選択、進捗表示、変換のキャンセル、変換タスクのキュー処理
- 変換設定と保存先のローカル保存

## 開発

必要な環境:
- Node.js 22+ / pnpm
- Rust stable (`rustup`) および各 OS 向けの Tauri v2 ビルド依存関係

```bash
pnpm install
# （任意）同梱バイナリを取得する場合:
pnpm run prepare:tools -- win   # mac / win / linux
# 開発起動（未同梱の場合は PATH 上の ffmpeg / ffprobe / yt-dlp を使用）:
pnpm run tauri:dev
```

## パッケージ作成

```bash
pnpm run build:mac
pnpm run build:win
pnpm run build:linux
```

`scripts/prepare-tools.mjs` が FFmpeg / FFprobe / yt-dlp / Deno を公式配布元から取得・SHA-256 検証して `resources/bin` に格納し、Tauri バンドルの `tools` リソースとして同梱します。
