import { createHash } from 'node:crypto'
import { chmod, mkdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { gunzipSync, inflateRawSync } from 'node:zlib'

const projectRoot = process.cwd()
const toolsRoot = join(projectRoot, 'resources', 'bin')
const ffmpegRelease = 'b6.1.1'
const githubHeaders = {
  Accept: 'application/vnd.github+json',
  'User-Agent': 'PRISM-POP-Media-Studio build'
}

const ffmpegHashes = {
  'ffmpeg-darwin-arm64.gz': '8923876afa8db5585022d7860ec7e589af192f441c56793971276d450ed3bbfa',
  'ffprobe-darwin-arm64.gz': 'd986a8ec7b030899fe66a8a288ed809a3543338705a3ce178cfb85869c5d80be',
  'ffmpeg-darwin-x64.gz': '929b375c1182d956c51f7ac25e0b2b0411fb01f6f407aa15c9758efeb4242106',
  'ffprobe-darwin-x64.gz': 'd4da574d6e2e197bd259b47d69cf262df9e312af24ad960444f6d806d3d4c186',
  'ffmpeg-linux-x64.gz': 'bfe8a8fc511530457b528c48d77b5737527b504a3797a9bc4866aeca69c2dffa',
  'ffprobe-linux-x64.gz': '25d9b6ccb05e3d9de9e04e31e2506d8dd7f9f0418981965ac6df12e8d3afd067',
  'ffmpeg-win32-x64.gz': '8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77',
  'ffprobe-win32-x64.gz': 'f309e6223ad89d2fe54bccd420a7709b66fd27540674e92309578ed491a43c8d'
}

function sha256(buffer) {
  return createHash('sha256').update(buffer).digest('hex')
}

async function fetchBuffer(url, expectedHash) {
  const response = await fetch(url, { headers: githubHeaders })
  if (!response.ok) throw new Error(`Download failed (${response.status}): ${url}`)
  const buffer = Buffer.from(await response.arrayBuffer())
  if (expectedHash && sha256(buffer) !== expectedHash.toLowerCase()) {
    throw new Error(`SHA-256 mismatch while downloading ${url}`)
  }
  return buffer
}

async function getRelease(repository, endpoint = 'latest') {
  const releaseUrl =
    endpoint === 'latest'
      ? `https://github.com/${repository}/releases/latest`
      : `https://github.com/${repository}/releases/tag/${endpoint}`
  const response = await fetch(releaseUrl, { headers: githubHeaders })
  if (!response.ok) throw new Error(`Could not read release page for ${repository}`)

  const match = response.url.match(/\/releases\/tag\/([^/?#]+)/)
  if (!match) throw new Error(`Could not determine release tag for ${repository}`)
  return { repository, tag_name: decodeURIComponent(match[1]) }
}

function releaseAssetUrl(release, name) {
  const encodedName = encodeURIComponent(name)
  return `https://github.com/${release.repository}/releases/download/${release.tag_name}/${encodedName}`
}

async function downloadReleaseAsset(release, name, expectedHash) {
  return await fetchBuffer(releaseAssetUrl(release, name), expectedHash)
}

function checksumForFile(checksums, filename) {
  const line = checksums
    .toString('utf8')
    .split(/\r?\n/)
    .find((candidate) => candidate.trim().endsWith(filename))
  const match = line?.match(/^([a-f\d]{64})\s+\*?(.+)$/i)
  if (!match || match[2] !== filename) throw new Error(`No SHA-256 checksum found for ${filename}`)
  return match[1].toLowerCase()
}

function extractZipEntry(zip, expectedFilename) {
  const centralDirectorySignature = 0x02014b50
  const endSignature = Buffer.from([0x50, 0x4b, 0x05, 0x06])
  let endOffset = zip.lastIndexOf(endSignature)
  while (
    endOffset >= 0 &&
    (endOffset + 22 > zip.length || endOffset + 22 + zip.readUInt16LE(endOffset + 20) !== zip.length)
  ) {
    endOffset = zip.lastIndexOf(endSignature, endOffset - 1)
  }
  if (endOffset < 0) throw new Error('ZIP archive does not contain its central directory index')

  const entryCount = zip.readUInt16LE(endOffset + 10)
  let cursor = zip.readUInt32LE(endOffset + 16)

  for (let entryIndex = 0; entryIndex < entryCount; entryIndex += 1) {
    if (cursor + 46 > zip.length || zip.readUInt32LE(cursor) !== centralDirectorySignature) {
      throw new Error('ZIP archive contains an invalid central directory entry')
    }
    const compression = zip.readUInt16LE(cursor + 10)
    const compressedSize = zip.readUInt32LE(cursor + 20)
    const uncompressedSize = zip.readUInt32LE(cursor + 24)
    const filenameLength = zip.readUInt16LE(cursor + 28)
    const extraLength = zip.readUInt16LE(cursor + 30)
    const commentLength = zip.readUInt16LE(cursor + 32)
    const localHeaderOffset = zip.readUInt32LE(cursor + 42)
    const filename = zip.toString('utf8', cursor + 46, cursor + 46 + filenameLength)

    if (filename.split('/').at(-1) === expectedFilename) {
      if (zip.readUInt32LE(localHeaderOffset) !== 0x04034b50) {
        throw new Error(`Invalid ZIP local header for ${expectedFilename}`)
      }
      const localFilenameLength = zip.readUInt16LE(localHeaderOffset + 26)
      const localExtraLength = zip.readUInt16LE(localHeaderOffset + 28)
      const dataStart = localHeaderOffset + 30 + localFilenameLength + localExtraLength
      const compressed = zip.subarray(dataStart, dataStart + compressedSize)
      const extracted =
        compression === 0
          ? compressed
          : compression === 8
            ? inflateRawSync(compressed)
            : null

      if (!extracted) throw new Error(`Unsupported ZIP compression for ${expectedFilename}`)
      if (extracted.length !== uncompressedSize) {
        throw new Error(`Unexpected ZIP entry size for ${expectedFilename}`)
      }
      return extracted
    }

    cursor += 46 + filenameLength + extraLength + commentLength
  }

  throw new Error(`ZIP archive does not contain ${expectedFilename}`)
}

async function saveExecutable(path, buffer) {
  await mkdir(join(path, '..'), { recursive: true })
  await writeFile(path, buffer)
  if (!path.endsWith('.exe')) await chmod(path, 0o755)
}

async function prepareFfmpegAsset(release, assetKey, toolName, outputPath) {
  const filename = `${toolName}-${assetKey}.gz`
  const compressed = await downloadReleaseAsset(release, filename, ffmpegHashes[filename])
  await saveExecutable(outputPath, gunzipSync(compressed))
}

async function prepareFfmpeg(release, assetKey, outputDirectory) {
  const extension = assetKey.startsWith('win32-') ? '.exe' : ''
  await prepareFfmpegAsset(release, assetKey, 'ffmpeg', join(outputDirectory, `ffmpeg${extension}`))
  await prepareFfmpegAsset(
    release,
    assetKey,
    'ffprobe',
    join(outputDirectory, `ffprobe${extension}`)
  )

  const license = await downloadReleaseAsset(release, `${assetKey}.LICENSE`)
  const readme = await downloadReleaseAsset(release, `${assetKey}.README`)
  const licensesDirectory = join(toolsRoot, 'licenses')
  await mkdir(licensesDirectory, { recursive: true })
  await writeFile(join(licensesDirectory, `ffmpeg-${assetKey}.LICENSE`), license)
  await writeFile(join(licensesDirectory, `ffmpeg-${assetKey}.README`), readme)
}

async function prepareYtDlp(release, assetName, outputPath, licensePrefix) {
  const checksums = await downloadReleaseAsset(release, 'SHA2-256SUMS')
  const binary = await downloadReleaseAsset(
    release,
    assetName,
    checksumForFile(checksums, assetName)
  )
  await saveExecutable(outputPath, binary)

  const license = await fetchBuffer(
    `https://raw.githubusercontent.com/yt-dlp/yt-dlp/${release.tag_name}/LICENSE`
  )
  await writeFile(join(toolsRoot, 'licenses', `${licensePrefix}-LICENSE.txt`), license)

  const thirdPartyLicenses = await fetchBuffer(
    `https://raw.githubusercontent.com/yt-dlp/yt-dlp/${release.tag_name}/THIRD_PARTY_LICENSES.txt`
  )
  await writeFile(
    join(toolsRoot, 'licenses', `${licensePrefix}-THIRD_PARTY_LICENSES.txt`),
    thirdPartyLicenses
  )
}

async function prepareDeno(release, target, outputPath, licensePrefix) {
  const archiveName = `deno-${target}.zip`
  const checksumName = `${archiveName}.sha256sum`
  const checksumText = (await downloadReleaseAsset(release, checksumName)).toString('utf8')
  const expectedHash = checksumText.match(/\b[a-f\d]{64}\b/i)?.[0]
  if (!/^[a-f\d]{64}$/i.test(expectedHash)) {
    throw new Error(`Could not read the Deno checksum for ${archiveName}`)
  }

  const archive = await downloadReleaseAsset(release, archiveName, expectedHash)
  const executable = outputPath.endsWith('.exe') ? 'deno.exe' : 'deno'
  await saveExecutable(outputPath, extractZipEntry(archive, executable))

  const licenseUrl = `https://raw.githubusercontent.com/denoland/deno/${release.tag_name}/LICENSE.md`
  const license = await fetchBuffer(licenseUrl)
  const licensesDirectory = join(toolsRoot, 'licenses')
  await mkdir(licensesDirectory, { recursive: true })
  await writeFile(join(licensesDirectory, `${licensePrefix}-deno-LICENSE.md`), license)

}

async function main() {
  const hostTarget = { darwin: 'mac', win32: 'win', linux: 'linux' }[process.platform]
  const target = process.argv.find((argument) => ['mac', 'win', 'linux'].includes(argument)) ?? hostTarget
  if (!['mac', 'win', 'linux'].includes(target)) {
    throw new Error('Usage: node scripts/prepare-tools.mjs <mac|win|linux>')
  }

  await rm(toolsRoot, { recursive: true, force: true })
  await mkdir(join(toolsRoot, 'licenses'), { recursive: true })
  await writeFile(join(toolsRoot, '.gitkeep'), '')

  const ytDlpRelease = await getRelease('yt-dlp/yt-dlp')
  const denoRelease = await getRelease('denoland/deno')
  const ffmpegMetadata = await getRelease('eugeneware/ffmpeg-static', ffmpegRelease)
  const toolsVersions = [
    `yt-dlp: ${ytDlpRelease.tag_name}`,
    `Deno: ${denoRelease.tag_name}`,
    `FFmpeg / FFprobe: ${ffmpegRelease} (eugeneware/ffmpeg-static)`
  ]

  if (target === 'mac') {
    for (const architecture of ['arm64', 'x64']) {
      const assetKey = `darwin-${architecture}`
      const directory = join(toolsRoot, assetKey)
      await mkdir(directory, { recursive: true })
      await prepareFfmpeg(ffmpegMetadata, assetKey, directory)
      const denoTarget =
        architecture === 'arm64' ? 'aarch64-apple-darwin' : 'x86_64-apple-darwin'
      await prepareDeno(
        denoRelease,
        denoTarget,
        join(directory, 'deno'),
        `deno-${architecture}`
      )
    }

    await prepareYtDlp(
      ytDlpRelease,
      'yt-dlp_macos',
      join(toolsRoot, 'darwin', 'yt-dlp'),
      'yt-dlp-macos'
    )
  } else {
    const assetKey = target === 'win' ? 'win32-x64' : 'linux-x64'
    const directory = join(toolsRoot, assetKey)
    const executableExtension = target === 'win' ? '.exe' : ''
    const denoTarget =
      target === 'win' ? 'x86_64-pc-windows-msvc' : 'x86_64-unknown-linux-gnu'
    const ytDlpAsset = target === 'win' ? 'yt-dlp.exe' : 'yt-dlp_linux'

    await mkdir(directory, { recursive: true })
    await prepareFfmpeg(ffmpegMetadata, assetKey, directory)
    await prepareDeno(
      denoRelease,
      denoTarget,
      join(directory, `deno${executableExtension}`),
      `deno-${target}`
    )
    await prepareYtDlp(
      ytDlpRelease,
      ytDlpAsset,
      join(directory, `yt-dlp${executableExtension}`),
      `yt-dlp-${target}`
    )
  }

  await writeFile(join(toolsRoot, 'licenses', 'VERSIONS.txt'), `${toolsVersions.join('\n')}\n`)
  await writeFile(
    join(toolsRoot, 'licenses', 'README.txt'),
    [
      'Third-party command-line tools bundled with PRISM POP Media Studio.',
      'Each component retains its upstream license and build information in this folder.',
      'FFmpeg binary source and build details are in the matching ffmpeg-*.README file.',
      'The bundled FFmpeg / FFprobe builds are distributed under the license terms in the matching .LICENSE files.',
      'yt-dlp and Deno license notices are included alongside their version and third-party notices.',
      'Sources: https://github.com/yt-dlp/yt-dlp, https://github.com/denoland/deno, https://github.com/eugeneware/ffmpeg-static'
    ].join('\n') + '\n'
  )

  console.log(`Prepared standalone tools for ${target}: ${toolsVersions.join(', ')}`)
}

main().catch((error) => {
  console.error(error instanceof Error ? error.message : error)
  process.exitCode = 1
})
