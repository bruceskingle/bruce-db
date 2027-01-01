# The chat example: how its messages travel

The `chat` example (`examples/chat.rs`) is a chat in the terminal between machines, each a Node of one Domain, written
to try bruce-db with a real application. This document says how its messages get from one machine to another today, what
that means when machines go offline, and how it would be changed to reach every machine directly. Joining is described
in [domains.md](domains.md) Section 2.7, and replication in [replication.md](replication.md).

Run it with `cargo run --example chat --features cli,http,mdns -- found --dir <dir> --name <your name>` on the first
machine, which founds the Domain with you as its Owner, and `-- join --dir <dir> --name <its name>` on each other; on
the first, `/scan` lists the machines waiting and `/add <n>`, or `/add <address>[:<port>]`, adds one.

## 1. What a message is

A message is a record, written by the sender's own Node into the Messages Sequence of the Domain's Chat SC, in the
sender's own store. Nothing need be running anywhere else when it is written: sending a message is storing it. It then
reaches the other machines by replication, each Node pulling from its peers what it does not yet hold, and each chat
shows the messages its own store holds, as they arrive ([`Node::follow`](replication.md), Section 8).

## 2. Who talks to whom: a star

Each chat pulls only from the machines on its own list of peers, kept in its `chat.json`:

- the machine which founded the Domain, the Owner's, adds each machine it adds to its own list;
- a machine which joins knows only the machine which added it, which, since only the Owner's machine holds the Owner's
  Key and so may add a machine, is always the founding machine.

So every machine talks to the founding machine, and to no other. The Domain is a star, with the Owner's machine at its
centre:

```mermaid
flowchart LR
    alice[Alice's machine, the Owner's] <--> bob[Bob's machine]
    alice <--> carol[Carol's machine]
    alice <--> dave[Dave's machine]
```

Bob's messages reach Carol only through Alice's machine: Alice's pulls them from Bob's, and Carol's pulls them from
Alice's. A record is never sent back to the machine it came from, and one which arrives twice is stored once, so nothing
loops.

While all three are up, a message arrives within a round trip of each hop: each pull is held by the machine it asks
until there is something new (replication.md Section 3.6), so Bob's message reaches Carol in two round trips, a fraction
of a second on a household's network.

## 3. Machines which go offline

A message is not lost when the machine it is for is offline: it waits in a store until the next machine on its path
pulls it. Delivery needs a chain of machines to be up together at some time, not the recipient to be up when it is
sent.

- **The recipient is offline.** Bob writes while Carol's machine is off. Alice's machine pulls it from Bob's; when
  Carol's comes back it pulls everything since it was last there from Alice's, Bob's message among it.
- **The centre is offline.** Bob and Carol are both up, but Alice's machine is off. They cannot exchange messages,
  however well they could reach each other, since neither pulls from the other. Each message waits in its writer's
  store until Alice's machine is back.
- **The sender goes offline too.** Bob writes while Alice's machine is off, then switches his off. The message is only
  in Bob's store until his machine and Alice's are up at the same time.
- **A machine away for long.** A machine catches up from where it got to, reading what is new, for as long as the
  machine it pulls from keeps its Journal, three days by default; after longer it makes a Full Copy instead
  (replication.md Sections 5 and 6), and loses nothing either way.

## 4. A star is often what an application wants

The star is the shape of an application with a central server which everybody talks to, and in many cases that is
what is wanted anyway: one machine, always on, that every other reaches, which holds everything and through which
everything passes. A household with one always-on machine, a capture device or a small server, has that already, and
the machines which sleep, a laptop or a phone, lose nothing by talking only to it. It is simpler to reason about, its
load on each machine is one connection to the centre, and the centre is the one place to back up and to watch.

What the star costs is that the centre must be up for anyone to talk: with the Owner's laptop at the centre, as in the
chat today, the chat stops when the laptop sleeps. The fix for that is to put the centre on the machine which is always
on, not to change the shape, where a central server is what is wanted.

## 5. Making it a mesh

For a chat in which any two machines which are up talk directly, whoever else is offline, each chat would pull from
every Node of the Domain, not only from its peers. bruce-db already holds what that needs:

1. **Every Node's address is in the Domain's records.** Each Node has a record in the Domain's Nodes index, whose
   endpoint is the address it is reached at, and those records replicate to every machine. A chat would read the
   index, pulling from every Node in it but itself, in place of its list of peers.
2. **New Nodes are found as they are added.** The chat would follow the Nodes index as it follows the Messages Sequence
   ([`Node::follow`](replication.md)), and start pulling from a Node as its record arrives, and stop for one which is
   removed, whose Memberships end and whose Principal is revoked.
3. **The founding Node records its own address.** The Founding writes the founding Node's record without an endpoint,
   since a Domain is founded before anything knows where it will be served; the founding machine would write a new
   Version of its record with its address once it serves, as a joining machine's is written by the Owner's
   application with the address it was reached at.

Nothing else changes. A record which reaches a machine by two paths is stored once, since storing is idempotent
(replication.md Section 2), so a mesh costs some records sent twice, never a message shown twice; and every message
still waits in a store while there is no path to send it on. Each machine would hold a pull for each other one, so a
Domain of up to about seventeen machines stays within the sixteen pulls a computer holds at once (replication.md Section
3.6), and a larger one is answered "come back later" by some machines, at the cost of a little latency, not of
messages. Every machine must be able to reach every other at its real address, on a protected network, as replication
requires anyway (replication.md Section 2, principle 7).

The two shapes can be mixed: an application may pull from every Node it can reach and still keep one always-on machine
which every other reaches, so that the machines which sleep catch up from it, and the others talk directly.
