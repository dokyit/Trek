#!/usr/bin/env node
// Make the Developer ID provisioning profile that lets Trek's notarized Mac build use iCloud
// (phone notifications through the user's own iCloud: crates/trek-app/src/icloud.rs), and write
// it to script/lib/trek-developer-id.provisionprofile, which script/lib/sign.sh embeds.
//   node script/mac-profile.mjs
// Run it again when the profile expires (with the Developer ID certificate, early 2028) or after
// the dev.trek.Trek App ID's capabilities change (that invalidates the profile). It isn't secret:
// it names the team, the App ID, the certificate (public part) and what it allows.
//
// It needs, once, what the API can't do: the iCloud container iCloud.dev.trek.Trek assigned to
// the dev.trek.Trek App ID (developer.apple.com › Identifiers › dev.trek.Trek › iCloud ›
// Configure). It makes the App ID itself, with iCloud and Push Notifications, if it's missing.
// Reads the App Store Connect API key as ios/scripts/testflight.sh does: TREK_ASC_KEY_ID,
// TREK_ASC_ISSUER_ID, TREK_ASC_KEY_PATH (Trek's values are the defaults). TREK_DEVID_SHA1 picks
// the Developer ID certificate when the team has more than one (default: the one in this Mac's
// keychain).
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const kid = process.env.TREK_ASC_KEY_ID || '4XFA2MCMZM';
const iss = process.env.TREK_ASC_ISSUER_ID || 'faad455c-1d5f-4256-a109-d63a6acd023e';
const keyPath = process.env.TREK_ASC_KEY_PATH || path.join(os.homedir(), '.trek-signing', `AuthKey_${kid}.p8`);
const BUNDLE = 'dev.trek.Trek';
const NAME = 'Trek Developer ID dev.trek.Trek';
const out = path.join(path.dirname(fileURLToPath(import.meta.url)), 'lib', 'trek-developer-id.provisionprofile');

const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
function token() {
  const now = Math.floor(Date.now() / 1000);
  const signed = `${b64({ alg: 'ES256', kid, typ: 'JWT' })}.${b64({ iss, iat: now, exp: now + 600, aud: 'appstoreconnect-v1' })}`;
  const sig = crypto.sign('sha256', Buffer.from(signed), { key: fs.readFileSync(keyPath), dsaEncoding: 'ieee-p1363' });
  return `${signed}.${sig.toString('base64url')}`;
}
async function api(method, url, body) {
  const r = await fetch(`https://api.appstoreconnect.apple.com${url}`, {
    method,
    headers: { Authorization: `Bearer ${token()}`, 'Content-Type': 'application/json' },
    body: body && JSON.stringify({ data: body }),
  });
  if (r.status === 204) return {};
  const j = await r.json();
  if (j.errors) throw new Error(`${method} ${url}: ${j.errors.map((e) => e.detail || e.title).join('; ')}`);
  return j;
}
const sha1 = (b64der) => crypto.createHash('sha1').update(Buffer.from(b64der, 'base64')).digest('hex').toUpperCase();

// The App ID, with the capabilities the profile must carry.
let bundle = (await api('GET', `/v1/bundleIds?filter[identifier]=${BUNDLE}&include=bundleIdCapabilities&limit=10`)).data
  .find((b) => b.attributes.identifier === BUNDLE);
bundle ??= (await api('POST', '/v1/bundleIds', {
  type: 'bundleIds', attributes: { identifier: BUNDLE, name: 'Trek Mac', platform: 'MAC_OS' },
})).data;
const caps = new Set((bundle.relationships?.bundleIdCapabilities?.data || []).map((c) => c.id.split('_').slice(1).join('_')));
for (const [type, settings] of [
  ['ICLOUD', [{ key: 'ICLOUD_VERSION', options: [{ key: 'XCODE_6', enabled: true }] }]],
  ['PUSH_NOTIFICATIONS', undefined],
]) {
  if (caps.has(type)) continue;
  await api('POST', '/v1/bundleIdCapabilities', {
    type: 'bundleIdCapabilities',
    attributes: { capabilityType: type, ...(settings && { settings }) },
    relationships: { bundleId: { data: { type: 'bundleIds', id: bundle.id } } },
  });
  console.error(`mac-profile: turned on ${type} for ${BUNDLE}; assign iCloud.dev.trek.Trek to it on developer.apple.com, then run this again`);
}

// The Developer ID certificate: the one asked for, or the one this Mac can sign with.
const certs = (await api('GET', '/v1/certificates?filter[certificateType]=DEVELOPER_ID_APPLICATION_G2,DEVELOPER_ID_APPLICATION&limit=50')).data;
let want = process.env.TREK_DEVID_SHA1?.toUpperCase();
if (!want) {
  const local = execFileSync('security', ['find-identity', '-v', '-p', 'codesigning'], { encoding: 'utf8' })
    .split('\n').map((l) => l.match(/\) ([0-9A-F]{40}) "Developer ID Application/)?.[1]).filter(Boolean);
  want = certs.map((c) => sha1(c.attributes.certificateContent)).find((s) => local.includes(s));
}
const cert = certs.find((c) => sha1(c.attributes.certificateContent) === want);
if (!cert) throw new Error('No Developer ID Application certificate to use: import it into the keychain, or set TREK_DEVID_SHA1');

// A fresh profile each time (an old one of the same name, valid or not, goes first).
for (const p of (await api('GET', `/v1/profiles?filter[name]=${encodeURIComponent(NAME)}&limit=10`)).data) {
  await api('DELETE', `/v1/profiles/${p.id}`);
}
const profile = (await api('POST', '/v1/profiles', {
  type: 'profiles',
  attributes: { name: NAME, profileType: 'MAC_APP_DIRECT' },
  relationships: {
    bundleId: { data: { type: 'bundleIds', id: bundle.id } },
    certificates: { data: [{ type: 'certificates', id: cert.id }] },
  },
})).data;
fs.writeFileSync(out, Buffer.from(profile.attributes.profileContent, 'base64'));
console.log(`${out} (expires ${profile.attributes.expirationDate})`);
