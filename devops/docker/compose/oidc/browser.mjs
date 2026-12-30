// Exercise the local Docker fixture only. Never log raw Playwright errors:
// they can include the callback URL, cookie values or filled credentials.
import { createRequire } from 'node:module';
import { setTimeout as delay } from 'node:timers/promises';

const require = createRequire(new URL('../../../../tsworkspace/webapps/studio/package.json', import.meta.url));
const { chromium } = require('@playwright/test');

const studio = 'https://localhost:38443';
const issuer = 'https://127.0.0.1:38444';
const destination = studio + '/?oidc-test=return';
const sessionName = '__Host-atlas-session';
const duration = Number(process.env.TEST_DURATION_SECONDS ?? 45);
const user = process.env.TEST_USER ?? 'alice';
const password = process.env.TEST_PASSWORD;
delete process.env.TEST_PASSWORD;

let stage = 'configuration (TEST_PASSWORD and TEST_DURATION_SECONDS >= 41)';
function check(condition) {
  if (!condition) throw new Error();
}

async function readOverview(page, expected) {
  const status = await page.evaluate(async () => {
    const response = await fetch('/api/overview', {
      redirect: 'error',
      cache: 'no-store',
      signal: AbortSignal.timeout(10000),
    });
    if (response.ok && !Array.isArray((await response.json()).entities)) return 0;
    return response.status;
  });
  check(status === expected);
}

async function login(context, page) {
  stage = 'anonymous request';
  const response = await context.request.get(studio + '/api/overview', { maxRedirects: 0 });
  check(response.status() === 401);

  stage = 'Studio redirect to Keycloak with S256 PKCE';
  await page.goto(destination, { waitUntil: 'domcontentloaded' });
  const auth = new URL(page.url());
  check(auth.origin === issuer);
  check(auth.searchParams.get('redirect_uri') === studio + '/auth/callback');
  check(auth.searchParams.get('response_type') === 'code');
  check(auth.searchParams.get('code_challenge_method') === 'S256');
  check(auth.searchParams.get('code_challenge')?.length === 43);
  check(auth.searchParams.has('state') && auth.searchParams.has('nonce'));

  stage = 'Keycloak login and return to original Studio URL';
  await page.locator('#username').fill(user);
  await page.locator('#password').fill(password);
  await page.locator('#kc-login').click();
  await page.waitForURL(destination);
  await page.getByRole('button', { name: /^Account/ }).waitFor();

  stage = 'session cookie attributes';
  const cookies = await context.cookies(studio);
  const session = cookies.find((cookie) => cookie.name === sessionName);
  check(session?.secure && session.httpOnly && session.sameSite === 'Lax');
  check(session.path === '/' && session.expires === -1);
  check(!cookies.some((cookie) => cookie.name === '__Host-atlas-login'));
  console.log('Anonymous 401, Keycloak S256 login, original return URL and session cookie verified.');
}

async function apiToken(context, username) {
  const response = await context.request.post(issuer + '/realms/atlas/protocol/openid-connect/token', {
    form: { grant_type: 'password', client_id: 'atlas-api', username, password, scope: 'openid' },
  });
  check(response.ok());
  return (await response.json()).access_token;
}

// Alice is signed in throughout. An unmapped token must be refused even though
// her cookie travels with it, which shows the token decides and not the cookie.
async function apiTokens(browser, signedIn) {
  const outside = await browser.newContext({ ignoreHTTPSErrors: true });
  const read = async (context, authorization) => {
    const response = await context.request.get(studio + '/api/overview', {
      headers: authorization === undefined ? {} : { Authorization: authorization },
      maxRedirects: 0,
    });
    check(response.headers()['set-cookie'] === undefined);
    return response.status();
  };

  stage = 'API token without a browser session';
  check((await read(outside, 'Bearer ' + (await apiToken(outside, 'bob')))) === 200);
  check((await read(outside)) === 401);
  stage = 'API token beside a browser session';
  check((await read(signedIn, 'Bearer ' + (await apiToken(outside, 'bob')))) === 200);
  check((await read(signedIn, 'Bearer ' + (await apiToken(outside, 'unmapped')))) === 401);
  stage = 'unusable Authorization header beside a browser session';
  for (const value of ['Bearer invalid', 'Bearer', 'Basic YWxpY2U6eA==']) check((await read(signedIn, value)) === 401);
  check((await read(signedIn)) === 200);
  await outside.close();
  console.log('API tokens verified with and without a browser session, and no fallback to the session.');
}

// A single fetch has no automatic reconnect. Check for ongoing keep-alives
// and fail on either kind of upstream error, even when the HTTP status is 200.
async function openFeed(page) {
  await page.evaluate(async () => {
    const response = await fetch('/api/changes/stream', { headers: { Accept: 'text/event-stream' } });
    if (!response.ok || !response.headers.get('content-type')?.startsWith('text/event-stream')) return;
    const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
    const feed = { frames: 0, last: 0, ended: false, error: false };
    window.oidcTestFeed = feed;
    async function consume() {
      let buffer = '';
      for (;;) {
        const { done, value } = await reader.read();
        if (done) {
          feed.ended = true;
          return;
        }
        buffer += value;
        const frames = buffer.split('\n\n');
        buffer = frames.pop();
        for (const frame of frames) {
          if (/^event:\s*(error|fatal)/m.test(frame)) feed.error = true;
          feed.frames++;
          feed.last = performance.now();
        }
      }
    }
    consume().catch(() => {
      feed.error = true;
    });
  });
  await page.waitForFunction(() => window.oidcTestFeed?.frames > 0);
}

async function run(browser, context) {
  const first = await context.newPage();
  await login(context, first);
  await apiTokens(browser, context);
  stage = 'second Studio tab';
  const second = await context.newPage();
  await second.goto(studio);
  await second.getByRole('button', { name: /^Account/ }).waitFor();
  stage = 'opening SSE';
  await openFeed(second);
  const start = performance.now();
  let nextReport = 60;
  for (;;) {
    const elapsed = (performance.now() - start) / 1000;
    stage = 'concurrent protected reads and continuous SSE at ' + Math.floor(elapsed) + 's';
    await Promise.all([readOverview(first, 200), readOverview(second, 200)]);
    check(
      await second.evaluate(() => {
        const feed = window.oidcTestFeed;
        return !feed.error && !feed.ended && performance.now() - feed.last < 25000;
      }),
    );
    if (elapsed >= duration) break;
    if (elapsed >= nextReport) {
      console.log('Two tabs and SSE healthy at ' + Math.floor(elapsed) + 's.');
      nextReport += 60;
    }
    await delay(Math.min(5000, (duration - elapsed) * 1000));
  }
  console.log('Two tabs and uninterrupted SSE verified for ' + duration + 's.');

  stage = 'Studio logout';
  const loggedOut = first.waitForResponse(studio + '/auth/logout');
  await first.getByRole('button', { name: /^Account/ }).click();
  await first.getByRole('menuitem', { name: 'Sign out' }).click();
  check((await loggedOut).status() === 204);
  await first.getByRole('heading', { name: 'Signed out of Studio' }).waitFor();
  stage = 'both tabs and open SSE after logout';
  check(!(await context.cookies(studio)).some((cookie) => cookie.name === sessionName));
  await Promise.all([readOverview(first, 401), readOverview(second, 401)]);
  await second.waitForFunction(() => window.oidcTestFeed.ended && !window.oidcTestFeed.error);
  console.log('Logout cleared the cookie, denied both tabs and closed the original SSE connection.');
}

async function main() {
  check(password && Number.isSafeInteger(duration) && duration >= 41);
  stage = 'Chrome launch';
  const browser = await chromium.launch({ channel: 'chrome', headless: true });
  try {
    const context = await browser.newContext({ ignoreHTTPSErrors: true });
    context.setDefaultTimeout(15000);
    await context.route('**/*', (route) => {
      const origin = new URL(route.request().url()).origin;
      return origin === studio || origin === issuer ? route.continue() : route.abort();
    });
    await run(browser, context);
  } finally {
    await browser.close();
  }
}

main().catch(() => {
  console.error('Local OIDC check failed during ' + stage + '.');
  process.exitCode = 1;
});
