# Example: a Smart Home node

## 1. Purpose

This document records what one household's node of Bruce's Smart Home collects, how often and how large, as a benchmark
for bruce-db's design: how many Versions a node writes, how many Entities it needs identifiers for, and how long a
storage card lasts. The figures were measured on 5 December 2026 from Bruce's own store, written by Bruce's Smart Home
0.6.0 in its JSON lines format, over the seven complete days 18 to 24 November 2026. They are what was stored, not what
the sources could give: the Octopus telemetry has gaps, and the zappi's minutes miss a few each day.

## 2. The readings

The household has a Tesla Powerwall gateway, a myenergi zappi charger with its hub, an Octopus Energy smart meter with a
Home Mini, and one capture device, an ESP32 with an SD card, which polls the local sources around the clock. The desktop
application fetches the rest from the suppliers' APIs. Every record keeps the source's reply as it came, so the payload
sizes are the sources' JSON.

| Kind                              | Source and interval                               | Collected by | Records a day | Payload bytes | Stored bytes | Bytes a day |
| --------------------------------- | ------------------------------------------------- | ------------ | ------------- | ------------- | ------------ | ----------- |
| `tesla.snapshot`                  | Powerwall gateway, local API, every 10 seconds    | the device   | 8,665         | 1,059         | 1,303        | 11,290,000  |
| `octopus.telemetry`               | Octopus Home Mini, 10-second readings, by the API | the app      | 5,662         | 157           | 429          | 2,429,000   |
| `myenergi.minutes`                | zappi, one record a minute, by the API            | the app      | 1,380         | 152           | 416          | 575,000     |
| `climate.period`                  | the device's own sensor, a record per change      | the device   | 391           | 162           | 426          | 166,000     |
| `myenergi.status`                 | myenergi hub, every 5 minutes                     | the device   | 289           | 553           | 794          | 230,000     |
| `octopus.flex`                    | Octopus smart charging, four times an hour        | the device   | 86            | 1,558         | 1,836        | 157,000     |
| `octopus.measurementsconsumption` | smart meter, half-hourly readings, re-fetched     | the app      | 89            | 1,006         | 1,292        | 115,000     |
| `app.poll`                        | the app's own log of each poll                    | the app      | 177           | 132           | 368          | 65,000      |
| **Total**                         |                                                   |              | **16,739**    |               |              | **15,030,000** |

Stored bytes are the whole JSON line: the payload and the store's envelope, which in the 0.6.0 format is the sequence
number, the time written, the writer, the hash key, the sort key and the version, about 250 bytes. The Tesla snapshot
is three quarters of everything: the gateway's whole reply is kept, four meters with power, energy in and out and the
time of each, with the capture's own metadata, at the highest rate. The device's own share, the four kinds it
collects, is 9,431 records and 11.84 MB a day.

## 3. What this means for bruce-db

- **Versions.** The household writes 16,739 Versions a day, 6.1 million a year, 8,665 of them from one source every 10
  seconds. Under [records.md](records.md) each takes a Type 1 Absolute ID, a Base ID of the Node's with a Suffix, so
  the Node's Block is untouched by them: 130 bits of Suffix would take 10^28 years to use at this rate.
- **Entities.** The things named once are few: the gateway and its four meters, the hub and the zappi, the meter and the
  Home Mini, the device and its two climate series, the Sequences and the Domain's own Principals, Security Contexts and
  Keys. A few dozen Base IDs; a sub-Block of three characters, 32,768 IDs, is more than a household Node will use.
- **Observations.** Every reading is an Observation whose Object ID is a Type 2 or 3 Timestamped ID of the thing read,
  the gateway's at 10-second slots, so two devices reading the same gateway write Versions of the same Objects.

## 4. How long a 32 GB card lasts

A 32 GB card holds 32 × 10^9 bytes, less a little for the file system, and the store writes a file a day for each
series plus the journal, so there is no cluster waste worth counting. Nothing is compressed, though JSON of this shape
compresses five to ten times.

| What is kept                              | Bytes a day | Bytes a year | Years on 32 GB |
| ----------------------------------------- | ----------- | ------------ | -------------- |
| Everything, as the 0.6.0 format stores it | 15.0 MB     | 5.5 GB       | 5.8            |
| The device's four kinds alone             | 11.8 MB     | 4.3 GB       | 7.4            |
| The Tesla snapshot alone                  | 11.3 MB     | 4.1 GB       | 7.8            |

The envelope records.md specifies is larger than 0.6.0's: an Absolute ID of 53 characters, an Object ID, the Security
Context, Sequence, Author and Actor, the Content Hash, the Version Time and a Notarisation with the Notary's signature,
and under Public Key security the Author's signature and the cipher's nonce. Taking it at about 1,000 bytes a record in
place of 250:

| What is kept                              | Bytes a day | Bytes a year | Years on 32 GB |
| ----------------------------------------- | ----------- | ------------ | -------------- |
| Everything, with the records.md envelope  | 27.6 MB     | 10.1 GB      | 3.2            |
| The device's four kinds alone             | 18.9 MB     | 6.9 GB       | 4.6            |

So a card lasts the device's life at today's rates, and the envelope, not the readings, is where the design can save
space: a binary form of the IDs (bruce-id.md Section 4.4) saves 35 of each 53 bytes, and a compact encoding of the
envelope's fixed fields would bring it back towards 0.6.0's. A device which keeps only recent Volumes, leaving the rest
to a Replica, needs none of this.

## 5. Repeating the measurement

Count the lines and bytes of each kind's day files in the store for a run of complete days, divide by the days, and
take the payload as the `a` member of each line in canonical form. The store's layout is described in the `AGENTS.md`
the application writes into its data directory.
