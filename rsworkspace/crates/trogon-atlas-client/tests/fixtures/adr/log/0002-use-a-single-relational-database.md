# 2. Use a single relational database

Date: 2024-02-01

## Status

Superseded by [4. Use a distributed database](0004-use-a-distributed-database.md)

## Context

Services need durable relational storage.

## Decision

We will run one relational database for every service.

## Consequences

Operations stay simple. A single database limits horizontal scale.
