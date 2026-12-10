#!/usr/bin/env node
// Trek Plus's products in App Store Connect, as `ios/Trek/Plus/Entitlements.swift` (`PlusProduct`)
// and `ios/TrekPlus.storekit` name them (ios/docs/APP_STORE.md, "Trek Plus"):
//   - subscription group "Trek Plus": dev.trek.plus.annual ($29.99 a year, level 1, ranked first) and
//     dev.trek.plus.monthly ($4.99 a month, level 2), each with a one-week free trial (Apple's
//     introductory offer);
//   - non-consumable dev.trek.plus.lifetime ($79.99), no offer.
// Family Sharing off for all three. Prices in the other storefronts are Apple's equalized ones.
// Available where the app itself is sold: its App Availability (no China) less the EU's 27
// storefronts, which the DSA "not a trader" declaration keeps the app out of although App
// Availability still lists them (pass --eu once Trek is a trader); new storefronts as the app has it.
// Safe to run again: what's there is kept, only what's missing is made. Nothing is submitted for
// review. With --check it only reads and says what's missing.
//   node ios/scripts/asc-plus-products.mjs [--check] [--eu] [--screenshot ios/docs/plus-paywall.png]
// Reads TREK_ASC_KEY_ID, TREK_ASC_ISSUER_ID and TREK_ASC_KEY_PATH, with testflight.sh's defaults.
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const kid = process.env.TREK_ASC_KEY_ID || '4XFA2MCMZM';
const iss = process.env.TREK_ASC_ISSUER_ID || 'faad455c-1d5f-4256-a109-d63a6acd023e';
const keyPath = process.env.TREK_ASC_KEY_PATH || path.join(os.homedir(), `.trek-signing/AuthKey_${kid}.p8`);
const args = process.argv.slice(2);
const check = args.includes('--check');
const shotArg = args.indexOf('--screenshot');
const screenshot = shotArg >= 0 ? args[shotArg + 1] : path.join(path.dirname(fileURLToPath(import.meta.url)), '../docs/plus-paywall.png');
const BUNDLE = 'dev.trek.TrekMobile';
const EU = new Set(['AUT', 'BEL', 'BGR', 'HRV', 'CYP', 'CZE', 'DNK', 'EST', 'FIN', 'FRA', 'DEU', 'GRC', 'HUN', 'IRL',
  'ITA', 'LVA', 'LTU', 'LUX', 'MLT', 'NLD', 'POL', 'PRT', 'ROU', 'SVK', 'SVN', 'ESP', 'SWE']);
const withEU = args.includes('--eu');

const REVIEW_NOTE = 'Trek Plus unlocks more than one paired computer, a row for each working thread in the Live Activity, '
  + 'starting threads and voice from the phone, and themes. Settings > Trek Plus opens the paywall; so does Add a machine... '
  + 'with one computer paired. Explore the demo has every feature without a purchase.';
const SUBSCRIPTIONS = [
  { productId: 'dev.trek.plus.annual', name: 'Trek Plus Annual', period: 'ONE_YEAR', usd: '29.99', level: 1,
    display: 'Trek Plus Yearly', description: 'Everything in Trek Plus, billed yearly.' },
  { productId: 'dev.trek.plus.monthly', name: 'Trek Plus Monthly', period: 'ONE_MONTH', usd: '4.99', level: 2,
    display: 'Trek Plus Monthly', description: 'Everything in Trek Plus, billed monthly.' },
];
const LIFETIME = { productId: 'dev.trek.plus.lifetime', name: 'Trek Plus Lifetime', usd: '79.99',
  display: 'Trek Plus Lifetime', description: 'Everything in Trek Plus, bought once.' };

const b64 = (o) => Buffer.from(JSON.stringify(o)).toString('base64url');
function token() {
  const now = Math.floor(Date.now() / 1000);
  const signed = `${b64({ alg: 'ES256', kid, typ: 'JWT' })}.${b64({ iss, iat: now, exp: now + 600, aud: 'appstoreconnect-v1' })}`;
  const sig = crypto.sign('sha256', Buffer.from(signed), { key: fs.readFileSync(keyPath), dsaEncoding: 'ieee-p1363' });
  return `${signed}.${sig.toString('base64url')}`;
}
async function api(method, url, data, included) {
  for (let attempt = 0; ; attempt++) {
    const r = await fetch(url.startsWith('http') ? url : `https://api.appstoreconnect.apple.com${url}`, {
      method,
      headers: { Authorization: `Bearer ${token()}`, 'Content-Type': 'application/json' },
      body: data && JSON.stringify({ data, ...(included && { included }) }),
    });
    if (r.status === 429 && attempt < 5) { await new Promise((ok) => setTimeout(ok, 5000 * (attempt + 1))); continue; }
    if (r.status === 204) return {};
    const j = await r.json();
    if (j.errors) {
      const e = new Error(`${method} ${url}: ${j.errors.map((e) => `${e.code}: ${e.detail || e.title}`).join('; ')}`);
      e.status = r.status;
      throw e;
    }
    return j;
  }
}
/** Every page of a list. */
async function all(url) {
  const out = [];
  for (let next = url; next;) {
    const j = await api('GET', next);
    out.push(...j.data);
    next = j.links?.next;
  }
  return out;
}
const rel = (type, id) => ({ data: { type, id } });
const say = (s) => console.log(s);
const missing = [];
const want = (what) => { missing.push(what); say(`missing: ${what}`); return !check; };

const app = (await api('GET', `/v1/apps?filter[bundleId]=${BUNDLE}`)).data.find((a) => a.attributes.bundleId === BUNDLE);
if (!app) throw new Error(`No app ${BUNDLE}`);
// The app's own storefronts: the products are sold only where the app is.
const territoryIds = new Set((await all('/v1/territories?limit=200')).map((t) => t.id));
const appAvailability = (await api('GET', `/v1/apps/${app.id}/appAvailabilityV2`)).data;
const territories = (await all(`/v2/appAvailabilities/${appAvailability.id}/territoryAvailabilities?include=territory&limit=200`))
  .filter((t) => t.attributes.available).map((t) => t.relationships.territory.data.id)
  .filter((t) => withEU || !EU.has(t)).sort();
if (!withEU && EU.size !== [...EU].filter((t) => territoryIds.has(t)).length) throw new Error('An EU storefront code is unknown to App Store Connect');
const inNew = appAvailability.attributes.availableInNewTerritories;
if (!territories.includes('USA')) throw new Error('The app is not available in the U.S., the base storefront');
say(`app ${app.id} (${app.attributes.name}), ${territories.length} storefronts${withEU ? '' : ' (EU left out)'}, new storefronts ${inNew ? 'on' : 'off'}`);
const wanted = new Set(territories);
/** Whether a product's availability is the app's: the same storefronts, the same new-storefront setting. */
async function sameAvailability(availability, url) {
  if (!availability) return false;
  const have = (await all(url)).map((t) => t.id).sort();
  const same = availability.attributes.availableInNewTerritories === inNew && have.join() === territories.join();
  if (!same) say(`  availability differs: ${have.length} storefronts (${have.filter((t) => !wanted.has(t)).join(' ') || 'none'} extra), new ${availability.attributes.availableInNewTerritories ? 'on' : 'off'}`);
  return same;
}

/** A screenshot's processing as App Store Connect has it: COMPLETE, FAILED, or still under way. */
const shotState = (shot) => shot?.attributes?.assetDeliveryState?.state;

/** One already there counts only once processed; a failed one is deleted to be made again. */
async function keptShot(type, shot) {
  if (!shot) return false;
  if (shotState(shot) !== 'FAILED') return true;
  say(`  review screenshot failed processing (${JSON.stringify(shot.attributes.assetDeliveryState.errors ?? [])}): made again`);
  if (!check) await api('DELETE', `/v1/${type}/${shot.id}`);
  return false;
}

/** A screenshot for App Review: reserve, upload, commit, then wait for App Store Connect to
 *  process it (it can fail there after the commit: wrong size or format). */
async function reviewShot(type, relName, relType, id) {
  if (!fs.existsSync(screenshot)) { say(`no screenshot at ${screenshot}: add it in App Store Connect`); return; }
  const bytes = fs.readFileSync(screenshot);
  const made = (await api('POST', `/v1/${type}`, {
    type, attributes: { fileName: path.basename(screenshot), fileSize: bytes.length },
    relationships: { [relName]: rel(relType, id) },
  })).data;
  for (const op of made.attributes.uploadOperations) {
    const r = await fetch(op.url, { method: op.method, headers: Object.fromEntries(op.requestHeaders.map((h) => [h.name, h.value])),
      body: bytes.subarray(op.offset, op.offset + op.length) });
    if (!r.ok) throw new Error(`upload ${type}: ${r.status}`);
  }
  await api('PATCH', `/v1/${type}/${made.id}`, { type, id: made.id, attributes: { uploaded: true,
    sourceFileChecksum: crypto.createHash('md5').update(bytes).digest('hex') } });
  const end = Date.now() + 120_000;
  for (;;) {
    const shot = (await api('GET', `/v1/${type}/${made.id}`)).data;
    const state = shotState(shot);
    if (state === 'COMPLETE') { say(`  review screenshot uploaded and processed`); return; }
    if (state === 'FAILED') throw new Error(`review screenshot failed processing: ${JSON.stringify(shot.attributes.assetDeliveryState.errors ?? [])}`);
    if (Date.now() > end) throw new Error(`review screenshot still ${state ?? 'unknown'} after two minutes: check it in App Store Connect`);
    await new Promise((r) => setTimeout(r, 3000));
  }
}

// MARK: The subscription group and its subscriptions

let group = (await all(`/v1/apps/${app.id}/subscriptionGroups?limit=200`)).find((g) => g.attributes.referenceName === 'Trek Plus');
if (!group && want('subscription group "Trek Plus"')) {
  group = (await api('POST', '/v1/subscriptionGroups', { type: 'subscriptionGroups', attributes: { referenceName: 'Trek Plus' },
    relationships: { app: rel('apps', app.id) } })).data;
  say(`made group ${group.id}`);
}
if (group) {
  const locs = await all(`/v1/subscriptionGroups/${group.id}/subscriptionGroupLocalizations`);
  if (!locs.some((l) => l.attributes.locale === 'en-US') && want('group localization en-US')) {
    await api('POST', '/v1/subscriptionGroupLocalizations', { type: 'subscriptionGroupLocalizations',
      attributes: { locale: 'en-US', name: 'Trek Plus' }, relationships: { subscriptionGroup: rel('subscriptionGroups', group.id) } });
  }
}

for (const s of SUBSCRIPTIONS) {
  if (!group) { want(`subscription ${s.productId}`); continue; }
  let sub = (await all(`/v1/subscriptionGroups/${group.id}/subscriptions?limit=200`)).find((x) => x.attributes.productId === s.productId);
  if (!sub && want(`subscription ${s.productId}`)) {
    sub = (await api('POST', '/v1/subscriptions', { type: 'subscriptions',
      attributes: { name: s.name, productId: s.productId, subscriptionPeriod: s.period, groupLevel: s.level, familySharable: false, reviewNote: REVIEW_NOTE },
      relationships: { group: rel('subscriptionGroups', group.id) } })).data;
    say(`made ${s.productId} (${sub.id})`);
  }
  if (!sub) continue;
  say(`${s.productId}: ${sub.attributes.state}, family sharing ${sub.attributes.familySharable ? 'ON' : 'off'}`);
  if (sub.attributes.familySharable) say('  WARNING: Family Sharing is on and cannot be turned off');
  if (sub.attributes.groupLevel !== s.level && want(`${s.productId} level ${s.level} (is ${sub.attributes.groupLevel})`)) {
    await api('PATCH', `/v1/subscriptions/${sub.id}`, { type: 'subscriptions', id: sub.id, attributes: { groupLevel: s.level } });
  }
  if (sub.attributes.reviewNote !== REVIEW_NOTE && want(`${s.productId} review note`)) {
    await api('PATCH', `/v1/subscriptions/${sub.id}`, { type: 'subscriptions', id: sub.id, attributes: { reviewNote: REVIEW_NOTE } });
  }

  const locs = await all(`/v1/subscriptions/${sub.id}/subscriptionLocalizations`);
  if (!locs.some((l) => l.attributes.locale === 'en-US') && want(`${s.productId} localization`)) {
    await api('POST', '/v1/subscriptionLocalizations', { type: 'subscriptionLocalizations',
      attributes: { locale: 'en-US', name: s.display, description: s.description }, relationships: { subscription: rel('subscriptions', sub.id) } });
  }

  // Availability: the app's storefronts.
  let available = null;
  try { available = (await api('GET', `/v1/subscriptions/${sub.id}/subscriptionAvailability`)).data; } catch (e) { if (e.status !== 404) throw e; }
  if (!(await sameAvailability(available, `/v1/subscriptionAvailabilities/${available?.id}/availableTerritories?limit=200`)) && want(`${s.productId} availability`)) {
    await api('POST', '/v1/subscriptionAvailabilities', { type: 'subscriptionAvailabilities', attributes: { availableInNewTerritories: inNew },
      relationships: { subscription: rel('subscriptions', sub.id), availableTerritories: { data: territories.map((id) => ({ type: 'territories', id })) } } });
  }

  // Prices: the U.S. one, and Apple's equalized price in every other storefront, those it isn't
  // sold in too: App Store Connect keeps a subscription in Missing Metadata until every storefront
  // has a price, whatever its availability (2026-12-10). Availability alone decides where it sells.
  const prices = await all(`/v1/subscriptions/${sub.id}/prices?include=territory&limit=200`);
  const priced = new Set(prices.map((p) => p.relationships?.territory?.data?.id).filter(Boolean));
  if (priced.size < territoryIds.size && want(`${s.productId} prices (${priced.size} of ${territoryIds.size} storefronts)`)) {
    const usa = (await all(`/v1/subscriptions/${sub.id}/pricePoints?filter[territory]=USA&limit=200`))
      .find((p) => p.attributes.customerPrice === s.usd);
    if (!usa) throw new Error(`No ${s.usd} price point for ${s.productId}`);
    const points = [usa, ...(await all(`/v1/subscriptionPricePoints/${usa.id}/equalizations?include=territory&limit=200`))];
    for (const p of points) {
      const territory = p.relationships?.territory?.data?.id ?? 'USA';
      if (priced.has(territory)) continue;
      await api('POST', '/v1/subscriptionPrices', { type: 'subscriptionPrices', attributes: { preserveCurrentPrice: false },
        relationships: { subscription: rel('subscriptions', sub.id), subscriptionPricePoint: rel('subscriptionPricePoints', p.id),
          territory: rel('territories', territory) } });
      priced.add(territory);
    }
    say(`  priced in ${priced.size} storefronts`);
  }

  // The free week: Apple's introductory offer, in every territory, no end.
  const intros = await all(`/v1/subscriptions/${sub.id}/introductoryOffers?include=territory&limit=200`);
  const offered = new Set(intros.map((o) => o.relationships?.territory?.data?.id).filter((t) => wanted.has(t)));
  if (offered.size < territories.length && want(`${s.productId} free week (${offered.size} of ${territories.length} territories)`)) {
    for (const t of territories) {
      if (offered.has(t)) continue;
      await api('POST', '/v1/subscriptionIntroductoryOffers', { type: 'subscriptionIntroductoryOffers',
        attributes: { duration: 'ONE_WEEK', offerMode: 'FREE_TRIAL', numberOfPeriods: 1 },
        relationships: { subscription: rel('subscriptions', sub.id), territory: rel('territories', t) } });
      offered.add(t);
    }
    say(`  free week in ${offered.size} territories`);
  }

  let shot = null;
  try { shot = (await api('GET', `/v1/subscriptions/${sub.id}/appStoreReviewScreenshot`)).data; } catch (e) { if (e.status !== 404) throw e; }
  if (!(await keptShot('subscriptionAppStoreReviewScreenshots', shot)) && want(`${s.productId} review screenshot`)) await reviewShot('subscriptionAppStoreReviewScreenshots', 'subscription', 'subscriptions', sub.id);
}

// MARK: Lifetime

let life = (await all(`/v1/apps/${app.id}/inAppPurchasesV2?limit=200`)).find((x) => x.attributes.productId === LIFETIME.productId);
if (!life && want(`in-app purchase ${LIFETIME.productId}`)) {
  life = (await api('POST', '/v2/inAppPurchases', { type: 'inAppPurchases',
    attributes: { name: LIFETIME.name, productId: LIFETIME.productId, inAppPurchaseType: 'NON_CONSUMABLE', familySharable: false, reviewNote: REVIEW_NOTE },
    relationships: { app: rel('apps', app.id) } })).data;
  say(`made ${LIFETIME.productId} (${life.id})`);
}
if (life) {
  say(`${LIFETIME.productId}: ${life.attributes.state}, family sharing ${life.attributes.familySharable ? 'ON' : 'off'}`);
  if (life.attributes.reviewNote !== REVIEW_NOTE && want(`${LIFETIME.productId} review note`)) {
    await api('PATCH', `/v2/inAppPurchases/${life.id}`, { type: 'inAppPurchases', id: life.id, attributes: { reviewNote: REVIEW_NOTE } });
  }
  const locs = await all(`/v2/inAppPurchases/${life.id}/inAppPurchaseLocalizations`);
  if (!locs.some((l) => l.attributes.locale === 'en-US') && want(`${LIFETIME.productId} localization`)) {
    await api('POST', '/v1/inAppPurchaseLocalizations', { type: 'inAppPurchaseLocalizations',
      attributes: { locale: 'en-US', name: LIFETIME.display, description: LIFETIME.description },
      relationships: { inAppPurchaseV2: rel('inAppPurchases', life.id) } });
  }
  let available = null;
  try { available = (await api('GET', `/v2/inAppPurchases/${life.id}/inAppPurchaseAvailability`)).data; } catch (e) { if (e.status !== 404) throw e; }
  if (!(await sameAvailability(available, `/v1/inAppPurchaseAvailabilities/${available?.id}/availableTerritories?limit=200`)) && want(`${LIFETIME.productId} availability`)) {
    await api('POST', '/v1/inAppPurchaseAvailabilities', { type: 'inAppPurchaseAvailabilities', attributes: { availableInNewTerritories: inNew },
      relationships: { inAppPurchase: rel('inAppPurchases', life.id), availableTerritories: { data: territories.map((id) => ({ type: 'territories', id })) } } });
  }
  let schedule = null;
  try { schedule = (await api('GET', `/v2/inAppPurchases/${life.id}/iapPriceSchedule?include=manualPrices`)); } catch (e) { if (e.status !== 404) throw e; }
  if (!schedule?.included?.length && want(`${LIFETIME.productId} price`)) {
    const usa = (await all(`/v2/inAppPurchases/${life.id}/pricePoints?filter[territory]=USA&limit=200`))
      .find((p) => p.attributes.customerPrice === LIFETIME.usd);
    if (!usa) throw new Error(`No ${LIFETIME.usd} price point for ${LIFETIME.productId}`);
    await api('POST', '/v1/inAppPurchasePriceSchedules', { type: 'inAppPurchasePriceSchedules',
      relationships: { inAppPurchase: rel('inAppPurchases', life.id), baseTerritory: rel('territories', 'USA'),
        manualPrices: { data: [{ type: 'inAppPurchasePrices', id: '${usa}' }] } } },
    [{ type: 'inAppPurchasePrices', id: '${usa}', attributes: { startDate: null },
      relationships: { inAppPurchasePricePoint: rel('inAppPurchasePricePoints', usa.id) } }]);
    say(`  priced ${LIFETIME.usd} (U.S.), equalized elsewhere`);
  }
  let shot = null;
  try { shot = (await api('GET', `/v2/inAppPurchases/${life.id}/appStoreReviewScreenshot`)).data; } catch (e) { if (e.status !== 404) throw e; }
  if (!(await keptShot('inAppPurchaseAppStoreReviewScreenshots', shot)) && want(`${LIFETIME.productId} review screenshot`)) await reviewShot('inAppPurchaseAppStoreReviewScreenshots', 'inAppPurchaseV2', 'inAppPurchases', life.id);
}

say(missing.length ? `${check ? 'Missing' : 'Made'}: ${missing.length} item(s).` : 'All there.');
