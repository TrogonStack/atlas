---
status: accepted
date: 2024-04-12
decision-makers: Ada Lovelace, Platform Team
consulted: Grace Hopper
informed: Everyone
---

# Use a distributed database

## Context and Problem Statement

One database no longer scales with traffic.

## Considered Options

* Keep the single database
* Distributed SQL

## Decision Outcome

Chosen option: "Distributed SQL", because it scales horizontally and stays relational.

### Consequences

* Good, because writes scale with the cluster
* Bad, because operating a cluster is harder
