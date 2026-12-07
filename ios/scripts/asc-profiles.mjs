#!/usr/bin/env node
// Make sure App Store Connect has what an App Store export of Trek signs with, and install it:
// the bundle ids (the app's and its Live Activity's) and an App Store profile for each, made with
// the team's Apple Distribution certificate. Run by testflight.sh; safe to run again (it reuses
// what's there). Prints "bundle id=profile name" lines for the export's provisioningProfiles.
//   node ios/scripts/asc-profiles.mjs dev.trek.TrekMobile dev.trek.TrekMobile.Activity
// Reads TREK_ASC_KEY_ID, TREK_ASC_ISSUER_ID and TREK_ASC_KEY_PATH (testflight.sh sets them). The
// certificate's private key must be in the keychain (ios/docs/APP_STORE.md, "Signing").
// The App Manager role can't use Apple's cloud-managed certificates, so Xcode's automatic export
// can't sign; a local certificate with these profiles can.
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const { TREK_ASC_KEY_ID: kid, TREK_ASC_ISSUER_ID: iss, TREK_ASC_KEY_PATH: keyPath } = process.env;
if (!kid || !iss || !keyPath) throw new Error('Set TREK_ASC_KEY_ID, TREK_ASC_ISSUER_ID and TREK_ASC_KEY_PATH');
const bundles = process.argv.slice(2);
if (!bundles.length) throw new Error('Name the bundle ids');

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
  const j = await r.json();
  if (j.errors) throw new Error(`${method} ${url}: ${j.errors.map((e) => e.detail || e.title).join('; ')}`);
  return j;
}

// The distribution certificates whose private key this Mac holds.
const local = new Set(
  (await import('node:child_process')).execFileSync('security', ['find-identity', '-v', '-p', 'codesigning'], { encoding: 'utf8' })
    .split('\n').map((l) => l.match(/\) ([0-9A-F]{40}) "Apple Distribution/)?.[1]).filter(Boolean),
);
const certs = (await api('GET', '/v1/certificates?filter[certificateType]=DISTRIBUTION&limit=50')).data.filter((c) => {
  const sha1 = crypto.createHash('sha1').update(Buffer.from(c.attributes.certificateContent, 'base64')).digest('hex').toUpperCase();
  return local.has(sha1);
});
if (!certs.length) throw new Error('No Apple Distribution certificate in this keychain that App Store Connect knows (ios/docs/APP_STORE.md, "Signing")');

const dir = path.join(os.homedir(), 'Library/Developer/Xcode/UserData/Provisioning Profiles');
fs.mkdirSync(dir, { recursive: true });
for (const id of bundles) {
  let bundle = (await api('GET', `/v1/bundleIds?filter[identifier]=${id}&limit=10`)).data.find((b) => b.attributes.identifier === id);
  bundle ??= (await api('POST', '/v1/bundleIds', {
    type: 'bundleIds',
    attributes: { identifier: id, name: `Trek ${id.split('.').pop()}`, platform: 'IOS' },
  })).data;
  const name = `Trek App Store ${id}`;
  const existing = (await api('GET', `/v1/profiles?filter[name]=${encodeURIComponent(name)}&filter[profileState]=ACTIVE&include=certificates&limit=10`));
  let profile = existing.data.find((p) => p.relationships.certificates.data.some((c) => certs.some((d) => d.id === c.id)));
  profile ??= (await api('POST', '/v1/profiles', {
    type: 'profiles',
    attributes: { name, profileType: 'IOS_APP_STORE' },
    relationships: {
      bundleId: { data: { type: 'bundleIds', id: bundle.id } },
      certificates: { data: certs.map((c) => ({ type: 'certificates', id: c.id })) },
    },
  })).data;
  fs.writeFileSync(path.join(dir, `${profile.attributes.uuid}.mobileprovision`), Buffer.from(profile.attributes.profileContent, 'base64'));
  console.log(`${id}=${name}`);
}
