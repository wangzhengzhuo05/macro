import { execSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const packageDir = dirname(dirname(fileURLToPath(import.meta.url)));
const packageJson = JSON.parse(readFileSync(join(packageDir, 'package.json'), 'utf8'));

function parseBuildNumber(name, fallback) {
  const value = process.env[name];
  if (value == null || value === '') return fallback;
  if (!/^\d+$/.test(value)) {
    throw new Error(`${name} must be an unsigned integer, got ${JSON.stringify(value)}`);
  }
  return Number(value);
}

function gitSha() {
  const suppliedSha = process.env.MACRO_GIT_SHA?.trim();
  if (suppliedSha) {
    if (!/^[0-9a-f]{7,40}$/i.test(suppliedSha)) {
      throw new Error('MACRO_GIT_SHA must be a 7-40 character hexadecimal Git SHA');
    }
    return suppliedSha;
  }

  try {
    return execSync('git rev-parse --short HEAD', {
      cwd: packageDir,
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'ignore'],
    }).trim();
  } catch {
    return null;
  }
}

const manifest = {
  schemaVersion: 2,
  bundleBuild: parseBuildNumber('BUNDLE_BUILD_NUMBER', Date.now()),
  minNativeBuild: parseBuildNumber('MIN_NATIVE_BUILD', 0),
  gitSha: gitSha(),
  appVersion: packageJson.version,
};

const outPath = join(packageDir, 'dist', 'bundle-manifest.json');
mkdirSync(dirname(outPath), { recursive: true });
writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`);

const indexPath = join(packageDir, 'dist', 'index.html');
const bundleBuildPlaceholder = '__MACRO_BUNDLE_BUILD__';
const indexHtml = readFileSync(indexPath, 'utf8');
if (!indexHtml.includes(bundleBuildPlaceholder)) {
  throw new Error(`${indexPath} is missing ${bundleBuildPlaceholder}`);
}
writeFileSync(
  indexPath,
  indexHtml.replaceAll(bundleBuildPlaceholder, String(manifest.bundleBuild))
);
