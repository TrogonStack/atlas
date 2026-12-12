import { describe, expect, it } from 'vitest';
import { boardOutcomes, scenarioOverlayKeys } from './board-outcomes';
import { buildModel } from './model';

const id = (slug: string, version = '1') => ({ namespace: 'acme', slug, version });

function paymentModel(opts: { scenarios?: boolean; lifecycle?: boolean } = { scenarios: true, lifecycle: true }) {
  const scenarios = opts.scenarios
    ? [
        {
          id: 'captured',
          title: 'Payment captured',
          when: { command: { id: id('capture-payment') } },
          emit: { events: [{ event: { id: id('payment.captured') } }] },
        },
        {
          id: 'failed',
          title: 'Payment failed',
          when: { command: { id: id('capture-payment') } },
          emit: { events: [{ event: { id: id('payment.failed') } }] },
        },
      ]
    : undefined;
  return buildModel([
    { command: { id: id('capture-payment'), title: 'Capture payment' } },
    { event: { id: id('payment.requested'), title: 'Payment requested' } },
    { event: { id: id('payment.captured'), title: 'Payment captured' } },
    { event: { id: id('payment.failed'), title: 'Payment failed' } },
    {
      swimlane: {
        id: id('order'),
        title: 'Order',
        transitions: opts.lifecycle
          ? [
              {
                after: { id: id('payment.requested') },
                next: [{ event: { id: id('payment.captured') } }, { event: { id: id('payment.failed') } }],
              },
              { after: { id: id('payment.failed') }, next: [] },
            ]
          : [],
      },
    },
    {
      commandSlice: {
        id: id('capture-payment-slice'),
        title: 'Capture payment',
        command: { command: { id: id('capture-payment') } },
        emittedEvents: [{ event: { id: id('payment.captured') } }, { event: { id: id('payment.failed') } }],
        scenarios,
      },
    },
  ] as never);
}

describe('boardOutcomes', () => {
  it('marks exclusive command outcomes as a fork from scenarios', () => {
    const outcomes = boardOutcomes(paymentModel({ scenarios: true, lifecycle: false }));
    expect(outcomes.forks.get('event:acme/payment.captured')).toEqual({ index: 1, of: 2 });
    expect(outcomes.forks.get('event:acme/payment.failed')).toEqual({ index: 2, of: 2 });
    expect(outcomes.forkCommands.has('command:acme/capture-payment')).toBe(true);
  });

  it('marks exclusive command outcomes as a fork from lifecycle siblings', () => {
    const outcomes = boardOutcomes(paymentModel({ scenarios: false, lifecycle: true }));
    expect(outcomes.forks.get('event:acme/payment.captured')).toEqual({ index: 1, of: 2 });
    expect(outcomes.forks.get('event:acme/payment.failed')).toEqual({ index: 2, of: 2 });
  });

  it('does not invent a fork when co-emitted events always land together', () => {
    const model = buildModel([
      { command: { id: id('place-order'), title: 'Place order' } },
      { event: { id: id('order.placed'), title: 'Order placed' } },
      { event: { id: id('payment.requested'), title: 'Payment requested' } },
      {
        commandSlice: {
          id: id('place-order-slice'),
          title: 'Place order',
          command: { command: { id: id('place-order') } },
          emittedEvents: [{ event: { id: id('order.placed') } }, { event: { id: id('payment.requested') } }],
          scenarios: [
            {
              id: 'ok',
              title: 'Order placed',
              when: { command: { id: id('place-order') } },
              emit: {
                events: [{ event: { id: id('order.placed') } }, { event: { id: id('payment.requested') } }],
              },
            },
          ],
        },
      },
    ] as never);
    const outcomes = boardOutcomes(model);
    expect(outcomes.forks.size).toBe(0);
    expect(outcomes.forkCommands.size).toBe(0);
  });

  it('marks a lifecycle row with empty next as a terminal event', () => {
    const outcomes = boardOutcomes(paymentModel());
    expect(outcomes.terminals.has('event:acme/payment.failed')).toBe(true);
    expect(outcomes.terminals.has('event:acme/payment.captured')).toBe(false);
  });
});

describe('scenarioOverlayKeys', () => {
  it('names given events, the command and the emitted outcome', () => {
    const model = buildModel([
      { command: { id: id('place-order'), title: 'Place order' } },
      { event: { id: id('cart.item-added'), title: 'Item added' } },
      { event: { id: id('order.placed'), title: 'Order placed' } },
      {
        commandSlice: {
          id: id('place-order-slice'),
          title: 'Place order',
          command: { command: { id: id('place-order') } },
          emittedEvents: [{ event: { id: id('order.placed') } }],
          scenarios: [
            {
              id: 'ok',
              title: 'Order placed',
              given: [{ event: { id: id('cart.item-added') } }],
              when: { command: { id: id('place-order') } },
              emit: { events: [{ event: { id: id('order.placed') } }] },
            },
          ],
        },
      },
    ] as never);
    const slice = model.slices[0];
    const scenario = slice?.scenarios[0];
    if (!slice || !scenario) throw new Error('expected slice scenario');
    expect([...scenarioOverlayKeys(slice, scenario)].sort()).toEqual([
      'command:acme/place-order',
      'event:acme/cart.item-added',
      'event:acme/order.placed',
    ]);
  });

  it('keeps the command lit when the scenario rejects', () => {
    const model = buildModel([
      { command: { id: id('place-order'), title: 'Place order' } },
      { event: { id: id('payment.failed'), title: 'Payment failed' } },
      {
        commandSlice: {
          id: id('place-order-slice'),
          title: 'Place order',
          command: { command: { id: id('place-order') } },
          emittedEvents: [{ event: { id: id('order.placed') } }],
          scenarios: [
            {
              id: 'blocked',
              title: 'Earlier failure',
              given: [{ event: { id: id('payment.failed') } }],
              when: { command: { id: id('place-order') } },
              reject: { reasonCode: 'PAYMENT_FAILED', doc: 'Stop after a failed payment.' },
            },
          ],
        },
      },
    ] as never);
    const slice = model.slices[0];
    const scenario = slice?.scenarios[0];
    if (!slice || !scenario) throw new Error('expected slice scenario');
    const keys = scenarioOverlayKeys(slice, scenario);
    expect(keys.has('event:acme/payment.failed')).toBe(true);
    expect(keys.has('command:acme/place-order')).toBe(true);
  });
});
