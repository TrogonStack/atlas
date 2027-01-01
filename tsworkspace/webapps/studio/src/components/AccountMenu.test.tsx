import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AccountMenu } from './AccountMenu';

const ADA = {
  name: 'Ada Viewer',
  username: 'ada',
  email: 'ada@example.org',
  avatar_url: 'https://avatars.example.org/ada',
};

function stubStudio(session: () => Response, logout: () => Response = () => new Response(null, { status: 204 })) {
  const studio = vi.fn(async (path: string, _init?: RequestInit) => (path === '/auth/logout' ? logout() : session()));
  vi.stubGlobal('fetch', studio);
  return studio;
}

async function signOut(trigger: HTMLElement) {
  fireEvent.click(trigger);
  fireEvent.click(await screen.findByRole('menuitem', { name: 'Sign out' }));
}

describe('AccountMenu', () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it('shows who is signed in', async () => {
    stubStudio(() => Response.json(ADA));
    render(<AccountMenu onSignedOut={vi.fn()} />);
    const trigger = await screen.findByRole('button', { name: 'Account: Ada Viewer' });
    expect(trigger.querySelector('img')?.getAttribute('src')).toBe(ADA.avatar_url);
    expect(trigger.textContent).toBe('Ada Viewer');
    fireEvent.click(trigger);
    const menu = within(await screen.findByRole('menu'));
    expect(menu.getByText('Ada Viewer')).toBeTruthy();
    expect(menu.getByText('ada@example.org')).toBeTruthy();
  });

  it('shows only the picture when there is no room for a name', async () => {
    stubStudio(() => Response.json(ADA));
    render(<AccountMenu collapsed onSignedOut={vi.fn()} />);
    const trigger = await screen.findByRole('button', { name: 'Account: Ada Viewer' });
    expect(trigger.querySelector('img')).toBeTruthy();
    expect(trigger.textContent).toBe('');
  });

  it('falls back to initials when the picture does not load', async () => {
    stubStudio(() => Response.json(ADA));
    render(<AccountMenu collapsed onSignedOut={vi.fn()} />);
    const trigger = await screen.findByRole('button', { name: 'Account: Ada Viewer' });
    const picture = trigger.querySelector('img');
    if (!picture) throw new Error('expected a picture');
    fireEvent.error(picture);
    expect(trigger.textContent).toBe('AV');
  });

  it('follows the session when another tab signs in as someone else or signs out', async () => {
    const grace = { ...ADA, name: 'Grace Writer', avatar_url: 'https://avatars.example.org/grace' };
    let answer = () => Response.json(ADA);
    stubStudio(() => answer());
    render(<AccountMenu onSignedOut={vi.fn()} />);
    const ada = await screen.findByRole('button', { name: 'Account: Ada Viewer' });
    const picture = ada.querySelector('img');
    if (!picture) throw new Error('expected a picture');
    fireEvent.error(picture);

    answer = () => Response.json(grace);
    fireEvent.focus(window);
    const trigger = await screen.findByRole('button', { name: 'Account: Grace Writer' });
    expect(trigger.querySelector('img')?.getAttribute('src')).toBe(grace.avatar_url);

    answer = () => new Response(null, { status: 401 });
    fireEvent(document, new Event('visibilitychange'));
    await screen.findByRole('button', { name: 'Account' });
  });

  it('ignores an earlier answer that arrives after a newer one', async () => {
    const answers: Array<(response: Response) => void> = [];
    vi.stubGlobal(
      'fetch',
      vi.fn(() => new Promise<Response>((resolve) => answers.push(resolve))),
    );
    render(<AccountMenu onSignedOut={vi.fn()} />);
    fireEvent.focus(window);
    answers[1](Response.json({ ...ADA, name: 'Grace Writer' }));
    await screen.findByRole('button', { name: 'Account: Grace Writer' });
    answers[0](Response.json(ADA));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(screen.getByRole('button', { name: 'Account: Grace Writer' })).toBeTruthy();
  });

  it('can still sign out when the issuer shares no profile or it cannot be read', async () => {
    const nobody = { name: null, username: null, email: null, avatar_url: null };
    for (const session of [() => Response.json(nobody), () => new Response(null, { status: 503 })]) {
      stubStudio(session);
      const onSignedOut = vi.fn();
      render(<AccountMenu onSignedOut={onSignedOut} />);
      await signOut(await screen.findByRole('button', { name: 'Account' }));
      await waitFor(() => expect(onSignedOut).toHaveBeenCalledOnce());
      cleanup();
    }
  });

  it('only reports sign-out after the server closes the session', async () => {
    const answers = [403, 204];
    const studio = stubStudio(
      () => Response.json(ADA),
      () => new Response(null, { status: answers.shift() }),
    );
    const onSignedOut = vi.fn();
    render(<AccountMenu onSignedOut={onSignedOut} />);
    const trigger = await screen.findByRole('button', { name: 'Account: Ada Viewer' });
    await signOut(trigger);
    await screen.findByText('Could not sign out. Try again.');
    expect(onSignedOut).not.toHaveBeenCalled();
    expect(studio).toHaveBeenCalledWith('/auth/logout', { method: 'POST', redirect: 'error' });
    await signOut(trigger);
    await waitFor(() => expect(onSignedOut).toHaveBeenCalledOnce());
  });
});
