#!/usr/bin/env node
// Generates an Ed25519 keypair for signing StatSEM desktop licenses.
//
//   node tools/generate-license-keys.mjs dev    → writes the private key into
//        cloud/supabase/functions/.env (git-ignored) and prints the public key
//   node tools/generate-license-keys.mjs prod   → prints both; store the private
//        key ONLY as a Supabase secret:  supabase secrets set LICENSE_SIGNING_KEY=...
//
// The public key is compiled into the desktop app and engine:
//   dev  → DEV_PUBLIC_KEY in backend-rust/src/license_token.rs
//   prod → STATSEM_LICENSE_PUBLIC_KEY environment variable at `npm run build`
// Never commit a private key.

import { createPrivateKey, createPublicKey, generateKeyPairSync } from 'node:crypto';
import { homedir } from 'node:os';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const mode = process.argv[2];

// `public <secrets file>`: derive the public key from an existing
// LICENSE_SIGNING_KEY (never printed) and save it to ~/statsem-build.env.
if (mode === 'public') {
  const source = process.argv[3];
  const match = source && existsSync(source) && readFileSync(source, 'utf8').match(/^LICENSE_SIGNING_KEY=(.+)$/m);
  if (!match) {
    console.error('Usage: node tools/generate-license-keys.mjs public <file containing LICENSE_SIGNING_KEY>');
    process.exit(1);
  }
  const key = createPrivateKey({ key: Buffer.from(match[1].trim(), 'base64'), format: 'der', type: 'pkcs8' });
  const raw = createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32).toString('base64');
  const buildEnv = join(homedir(), 'statsem-build.env');
  let env = existsSync(buildEnv) ? readFileSync(buildEnv, 'utf8') : '';
  env = env.split('\n').filter((line) => line && !line.startsWith('STATSEM_LICENSE_PUBLIC_KEY=')).join('\n');
  writeFileSync(buildEnv, `${env ? `${env}\n` : ''}STATSEM_LICENSE_PUBLIC_KEY=${raw}\n`);
  console.log(`Public key saved to ${buildEnv}`);
  console.log(`STATSEM_LICENSE_PUBLIC_KEY=${raw}`);
  process.exit(0);
}

if (mode !== 'dev' && mode !== 'prod') {
  console.error('Usage: node tools/generate-license-keys.mjs <dev|prod|public>');
  process.exit(1);
}

const { privateKey, publicKey } = generateKeyPairSync('ed25519');
const privatePkcs8 = privateKey.export({ format: 'der', type: 'pkcs8' }).toString('base64');
// Raw 32-byte public key = last 32 bytes of the SPKI DER encoding.
const publicRaw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32).toString('base64');

if (mode === 'dev') {
  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const envPath = join(root, 'cloud/supabase/functions/.env');
  let env = existsSync(envPath) ? readFileSync(envPath, 'utf8') : '';
  if (/^LICENSE_SIGNING_KEY=/m.test(env)) {
    env = env.replace(/^LICENSE_SIGNING_KEY=.*$/m, `LICENSE_SIGNING_KEY=${privatePkcs8}`);
  } else {
    env += `${env && !env.endsWith('\n') ? '\n' : ''}LICENSE_SIGNING_KEY=${privatePkcs8}\n`;
  }
  writeFileSync(envPath, env, { mode: 0o600 });
  console.log(`Dev private key written to ${envPath}`);
  console.log(`Dev public key (put in DEV_PUBLIC_KEY): ${publicRaw}`);
} else {
  // `prod --out <file>` writes the private key to a private file (mode 600)
  // instead of printing it, ready for `supabase secrets set --env-file <file>`.
  const outIndex = process.argv.indexOf('--out');
  const outPath = outIndex > 0 ? process.argv[outIndex + 1] : null;
  if (outPath) {
    if (existsSync(outPath) && /^LICENSE_SIGNING_KEY=/m.test(readFileSync(outPath, 'utf8'))) {
      console.error(`${outPath} already contains LICENSE_SIGNING_KEY. Refusing to overwrite a production key.`);
      process.exit(1);
    }
    const existing = existsSync(outPath) ? readFileSync(outPath, 'utf8') : '';
    writeFileSync(outPath, `${existing}${existing && !existing.endsWith('\n') ? '\n' : ''}LICENSE_SIGNING_KEY=${privatePkcs8}\n`, { mode: 0o600 });
    console.log(`PRODUCTION private key written to ${outPath} (keep it private and backed up).`);
  } else {
    console.log('PRODUCTION license keypair. Store the private key only as a Supabase secret.');
    console.log(`LICENSE_SIGNING_KEY=${privatePkcs8}`);
  }
  console.log(`STATSEM_LICENSE_PUBLIC_KEY=${publicRaw}`);
}
