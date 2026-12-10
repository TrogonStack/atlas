# 3. Add a message queue

Date: 2024-03-05

## Status

Accepted

Amends [1. Record architecture decisions](0001-record-architecture-decisions.md)

## Context

Work must be handed between services without blocking callers.

## Decision

We will add a durable message queue between services.

## Consequences

Callers no longer block on slow consumers. The queue becomes one more system to operate.
