import { fromJson } from '@bufbuild/protobuf';
import { AtlasService } from './rpc';
import { Code, ConnectError } from '@connectrpc/connect';
import { mockAtlas } from './rpc.fixture';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  getTeamContacts,
  listAssigneeResponsibilities,
  listPersonTeams,
  listSubjectAssignments,
  listTeamMembers,
} from './api';

const id = { namespace: 'catalog', slug: 'directory', version: '9007199254740993' };
const subject = {
  member: {
    specification: { id },
    ownerUid: 'exact-owner',
    kind: 'CONTRACT_MEMBER_KIND_ARTIFACT',
    memberId: { value: 'artifact-b' },
    expectedDigest: { sha256: 'a'.repeat(64) },
  },
};
afterEach(() => vi.unstubAllGlobals());
describe('typed responsibility RPCs', () => {
  it('preserves exact selectors, filters, branch context and checked evidence over read-only RPCs', async () => {
    const response = { scope: { revision: 'checked', visitedSubjects: [subject] }, incomplete: true };
    const calls = mockAtlas({
      listSubjectAssignments: () => fromJson(AtlasService.method.listSubjectAssignments.output, response),
    });
    await expect(
      listSubjectAssignments({ subject, kind: 'RESPONSIBILITY_KIND_CONTACT' }, { branch: 'review' }),
    ).resolves.toEqual(response);
    expect(calls[0].input).toEqual({ subject, kind: 'RESPONSIBILITY_KIND_CONTACT' });
    expect(calls[0].headers.get('x-trogon-atlas-branch')).toBe('review');
  });
  it('uses separate assignee, membership and contact queries, defaulting expansion to false', async () => {
    const calls = mockAtlas({
      listAssigneeResponsibilities: () => ({}),
      listTeamMembers: () => ({}),
      listPersonTeams: () => ({}),
      getTeamContacts: () => ({}),
    });
    await listAssigneeResponsibilities({ assignee: { team: { id } } });
    await listTeamMembers({ id });
    await listPersonTeams({ id });
    await getTeamContacts({ id });
    expect(calls.map(({ method, input }) => [method, input])).toEqual([
      ['listAssigneeResponsibilities', { assignee: { team: { id } } }],
      ['listTeamMembers', { team: { id } }],
      ['listPersonTeams', { person: { id } }],
      ['getTeamContacts', { team: { id } }],
    ]);
  });
  it('propagates backend failure instead of manufacturing empty assignments', async () => {
    mockAtlas({
      listSubjectAssignments: () => {
        throw new ConnectError('budget exhausted', Code.ResourceExhausted);
      },
    });
    await expect(listSubjectAssignments({ subject })).rejects.toThrow('budget exhausted');
  });
});
