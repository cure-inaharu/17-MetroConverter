import { createHash } from 'node:crypto'
import { createReadStream, createWriteStream } from 'node:fs'
import { readdir, stat, writeFile } from 'node:fs/promises'
import { join, relative } from 'node:path'
import { pipeline } from 'node:stream/promises'
import { createGzip } from 'node:zlib'

const projectRoot = process.cwd()
const toolsRoot = join(projectRoot, 'resources', 'bin')
const packOutputPath = join(projectRoot, 'resources', 'embedded-tools.pack.gz')
const hashOutputPath = join(projectRoot, 'resources', 'embedded-tools.sha256')

async function collectFiles(dir) {
  const entries = await readdir(dir, { withFileTypes: true })
  const files = []
  for (const entry of entries) {
    const fullPath = join(dir, entry.name)
    if (entry.isDirectory()) {
      files.push(...(await collectFiles(fullPath)))
    } else if (entry.isFile() && entry.name !== '.gitkeep') {
      files.push(fullPath)
    }
  }
  return files.sort()
}

function writeBuffer(stream, buf) {
  return new Promise((resolve, reject) => {
    const onError = (err) => {
      stream.off('drain', onDrain)
      reject(err)
    }
    const onDrain = () => {
      stream.off('error', onError)
      resolve()
    }
    if (stream.write(buf)) {
      resolve()
    } else {
      stream.once('error', onError)
      stream.once('drain', onDrain)
    }
  })
}

async function pipeFileToStream(filePath, destStream, hasher) {
  await new Promise((resolve, reject) => {
    const reader = createReadStream(filePath)
    reader.on('error', reject)
    reader.on('data', (chunk) => {
      hasher.update(chunk)
      if (!destStream.write(chunk)) {
        reader.pause()
        destStream.once('drain', () => reader.resume())
      }
    })
    reader.on('end', resolve)
  })
}

async function main() {
  const files = await collectFiles(toolsRoot)
  if (files.length === 0) {
    throw new Error(
      'No bundled tools found in resources/bin. Run `pnpm run prepare:tools` first.'
    )
  }

  const gzip = createGzip({ level: 6 })
  const out = createWriteStream(packOutputPath)
  const pipePromise = pipeline(gzip, out)
  const hasher = createHash('sha256')

  const header = Buffer.alloc(12)
  header.write('MCTOOLS1', 0, 8, 'ascii')
  header.writeUInt32LE(files.length, 8)
  hasher.update(header)
  await writeBuffer(gzip, header)

  let totalBytes = 0
  for (const filePath of files) {
    const relPath = relative(toolsRoot, filePath).split('\\').join('/')
    const pathBytes = Buffer.from(relPath, 'utf8')
    const info = await stat(filePath)
    totalBytes += info.size

    const entryMeta = Buffer.alloc(4 + pathBytes.length + 8)
    entryMeta.writeUInt32LE(pathBytes.length, 0)
    pathBytes.copy(entryMeta, 4)
    entryMeta.writeBigUInt64LE(BigInt(info.size), 4 + pathBytes.length)

    hasher.update(entryMeta)
    await writeBuffer(gzip, entryMeta)
    await pipeFileToStream(filePath, gzip, hasher)
  }

  gzip.end()
  await pipePromise

  const digest = hasher.digest('hex').slice(0, 16)
  await writeFile(hashOutputPath, digest, 'utf8')

  const packedStat = await stat(packOutputPath)
  console.log(
    `Packed ${files.length} tool files (${(totalBytes / (1024 * 1024)).toFixed(1)} MB -> ${(packedStat.size / (1024 * 1024)).toFixed(1)} MB, id=${digest})`
  )
}

main().catch((error) => {
  console.error(error instanceof Error ? error.message : error)
  process.exitCode = 1
})
