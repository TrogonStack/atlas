---
status: proposed
date: 2024-05-20
---

# Adopt distributed tracing

## Context and Problem Statement

Requests cross many services and failures are hard to locate.

## Considered Options

* Tracing with sampling
* Logs only

## Decision Outcome

Chosen option: "Tracing with sampling", because it shows the whole request path.
