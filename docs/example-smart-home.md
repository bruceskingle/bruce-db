# Example: a Smart Home node

## 1. Purpose

This document records what one household's node of Bruce's Smart Home collects, how often and how large, as a benchmark
for bruce-db's design: how many Versions a node writes, how many Entities it needs identifiers for, and how long a
storage card lasts. The figures were measured on 5 December 2026 from Bruce's own store, written by Bruce's Smart Home
0.6.0 in its JSON lines format, over the seven complete days 18 to 24 November 2026. They are what was stored, not what
the sources could give: the Octopus telemetry has gaps, and the zappi's minutes miss a few each day. Section 4, added on
9 December 2026, builds the device's records on the current model from one real reading of each kind and measures them.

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

- **Records.** The household writes 16,739 records a day, 6.1 million a year, 8,665 of them from one source every 10
  seconds. Under [records.md](records.md) a reading's ID is built from the thing read and its slot, and any other record
  takes a Version ID the Node allocates, expected to be a Type 1 ID, a Base ID of the Node's with an Index, so the
  Node's Block is untouched by them: 130 bits of Index would take 10^28 years to use at this rate.
- **Entities.** The things named once are few: the gateway and its four meters, the hub and the zappi, the meter and the
  Home Mini, the device and its two climate series, the Sequences and the Domain's own Principals, Security Contexts and
  Keys. A few dozen Base IDs; a sub-Block of three characters, 32,768 IDs, is more than a household Node will use.
- **Observations.** Every reading is an Observation whose ID is a Type 2 or 3 Timestamped ID whose Base ID is the ID of
  its Observation Sequence, the gateway's snapshots at 10-second slots, so two devices reading the same gateway write
  records of the same Observations.

## 4. The device's records on the current model

The device is a Trusted Node of the household's Domain and the Author of what it captures, so each reading is a record
it composes, signs and admits itself, as [records.md](records.md) and [record-types.md](record-types.md) Section 3
define: a submission text with the source's reply as its payload, the Author's signature over the text, and the
identifiers the Node assigned. Because the device is both the Author and the admitting Node it writes no Notarisation
(records.md Section 4.2): its signature is its vouching, and the chain of Notarisations begins when the record first
crosses a Perimeter. The Domain in this example lies in the Test Block, `Z-J70-001-000` to `Z-J70-001-ZZZ`. The device
writes the IDs in its submission texts in the Base64 form, the shortest fixed-width form, which any text form being
valid on the wire allows (bruce-id.md Section 3.2); the store's own keys and fields are in the Canonical form, as a
store holds one form and a file's path must survive a case-insensitive file system (bruce-id.md Section 3.3). The sizes
below are of exactly the records shown.

| Who or what | ID |
| --- | --- |
| The household's Domain | `Z-J70-001-000` |
| The capture device, a system Principal and Node | `Z-J70-001-003` |
| The device's signing Key | `Z-J70-001-004` |
| The readings' Security Context, a clear one | `Z-J70-001-005` |
| The gateway's snapshots, an Observation Sequence: its ID, the Base ID of its Observations | `Z-J70-001-006` |

The submission text the device composes for one Tesla snapshot, pretty-printed, the payload cut short. The payload is
the gateway's reply as a string, 1,063 bytes of JSON with 92 quotation marks, each of which the string escapes; the
Object ID is the Type 2 Timestamped ID of the gateway at the slot's second, so that a second device polling the same
gateway writes a Version of the same Object; the four IDs are in the Base64 form, 23, 35 and 46 characters:

```json
{
  "sequence": "I1-------------2wIV--7-2---------------------0",
  "securityContext": "E-------------2wIV--7-4",
  "author": "E-------------2wIV--7-2",
  "objectId": "I2-------------2wIV--7-57----0f0LN5",
  "predecessors": [],
  "versionTime": "2026-11-24T10:25:10Z",
  "contentType": "application/json",
  "payload": "{\"capturedBy\":\"wave-rlcd42\",\"firmware\":\"bruce-smart-home-capture 0.1.0\",\"received\":\"2026-11-24T10:25:12.339317Z\",\"requested\":\"2026-11-24T10:25:10.992685Z\",\"resp…"
}
```

The record, every member present, the signature abbreviated and the submission string cut short where marked. This is
the record as the wire carries it and as the documents show it: the submission is a JSON string, the text above escaped
once more, so every quotation mark of the payload is now four characters; the Notarisations are empty:

```json
{
  "hashKey": "00000000000000000ZJ70001000/data/10000000000000000ZJ7000100300000000000000000000000001",
  "sortKey": "2026-11-24T10:25:10Z/10000000000000000ZJ70001003000000000000000000000003ZV",
  "value": {
    "absoluteId": "10000000000000000ZJ70001003000000000000000000000003ZV",
    "objectId": "20000000000000000ZJ700010068000001NHASH6",
    "submission": "{\"sequence\":\"I1-------------2wIV--7-2---------------------0\",\"securityContext\":\"E-------------2wIV--7-4\",\"author\":\"E-------------2wIV--7-2\",\"objectId\":\"I2-------------2wIV--7-57----0f0LN5\",\"predecessors\":[],\"versionTime\":\"2026-11-24T10:25:10Z\",\"contentType\":\"application/json\",\"payload\":\"{\\\"capturedBy\\\":\\\"wave-rlcd42\\\",\\\"firmware\\\":\\\"bruce-smart-home-capture 0.1.0\\\",\\\"received\\\":\\\"2026-11-24T10:25:12.339317Z\\\",\\\"reque…",
    "signature": {
      "key": "00000000000000000ZJ70001004",
      "value": "Ue7kDw2sLm…"
    }
  },
  "metadata": {
    "contentHash": "51RGVJ4DLPY83GKV6GH2L8HR3ZTX0Y7XRZGMJRDNLWYXAH0W7Y70VX6F8M3X1X7N6K925R5DGH3JTHC8V6WFYN7T1A2P1GS3ZMNGMMRD",
    "nodeId": "00000000000000000ZJ70001003",
    "notarisations": []
  }
}
```

What the device actually writes to its card is the JSON lines layout of records.md Section 8, with the submission
detached: the record's line, in which the `submission` field holds the length of the text, then the submission text as
the next line, byte for byte as signed. These are the two lines in full, 2,134 bytes with their two newlines;
the signature's value is a placeholder of 86 characters, since no Key signed them:

```text
{"hashKey":"00000000000000000ZJ70001000/data/10000000000000000ZJ7000100300000000000000000000000001","sortKey":"2026-11-24T10:25:10Z/10000000000000000ZJ70001003000000000000000000000003ZV","value":{"absoluteId":"10000000000000000ZJ70001003000000000000000000000003ZV","objectId":"20000000000000000ZJ700010068000001NHASH6","submission":{"bytes":1445},"signature":{"key":"00000000000000000ZJ70001004","value":"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"}},"metadata":{"contentHash":"51RGVJ4DLPY83GKV6GH2L8HR3ZTX0Y7XRZGMJRDNLWYXAH0W7Y70VX6F8M3X1X7N6K925R5DGH3JTHC8V6WFYN7T1A2P1GS3ZMNGMMRD","nodeId":"00000000000000000ZJ70001003","notarisations":[]}}
{"sequence":"I1-------------2wIV--7-2---------------------0","securityContext":"E-------------2wIV--7-4","author":"E-------------2wIV--7-2","objectId":"I2-------------2wIV--7-57----0f0LN5","predecessors":[],"versionTime":"2026-11-24T10:25:10Z","contentType":"application/json","payload":"{\"capturedBy\":\"wave-rlcd42\",\"firmware\":\"bruce-smart-home-capture 0.1.0\",\"received\":\"2026-11-24T10:25:12.339317Z\",\"requested\":\"2026-11-24T10:25:10.992685Z\",\"responses\":{\"meters/aggregates\":{\"battery\":{\"energy_exported\":18854313.0,\"energy_imported\":21248354.0,\"instant_power\":1380.0,\"last_communication_time\":\"2026-11-24T10:25:12.118406Z\"},\"load\":{\"energy_exported\":0.0,\"energy_imported\":60028198.375780955,\"instant_power\":3245.0,\"last_communication_time\":\"2026-11-24T10:25:12.118406Z\"},\"site\":{\"energy_exported\":13889778.525815781,\"energy_imported\":45176301.36542916,\"instant_power\":-7.0,\"last_communication_time\":\"2026-11-24T10:25:12.146826Z\"},\"solar\":{\"energy_exported\":31199372.978173465,\"energy_imported\":63656.442005890065,\"instant_power\":1892.0,\"last_communication_time\":\"2026-11-24T10:25:12.147309Z\"}},\"operation\":{\"backup_reserve_percent\":24.0,\"real_mode\":\"autonomous\"},\"system_status/grid_status\":{\"grid_services_active\":false,\"grid_status\":\"SystemGridConnected\"},\"system_status/soe\":{\"percentage\":74.56703709048925}},\"slot\":\"2026-11-24T10:25:10.832402Z\"}"}
```

The same construction from one real record of each kind the device writes, measured in bytes. The Version is the
submission string with the two identifiers and the Author's signature; the keys and metadata are the hash and sort keys,
the Content Hash and the Node's ID; the record is the wire form, the submission a string within it; detached is the two
lines as written to the card; the 0.6.0 line is the same reading as the store holds it today; the last column is what
the record would be had the device notarised its own write, a statement of 373 bytes with its signature.

| Kind | Payload | Submission text | Version | Keys and metadata | Record | Detached | 0.6.0 line | With a Notarisation |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `tesla.snapshot` | 1,063 | 1,445 | 1,946 | 364 | **2,334** | **2,134** | 1,306 | 2,955 |
| `myenergi.status` | 557 | 939 | 1,440 | 364 | **1,828** | **1,627** | 797 | 2,449 |
| `octopus.flex` | 712 | 1,074 | 1,535 | 364 | **1,923** | **1,763** | 989 | 2,544 |
| `climate.period` | 164 | 485 | 850 | 371 | **1,245** | **1,180** | 431 | 1,866 |

Where the Tesla snapshot's 1,271 bytes of envelope go, in the wire form:

- **The two levels of escaping, 306 bytes.** The payload's 92 quotation marks cost one backslash each inside the
  submission text and two more each when the text is itself a string in the Version, with the submission's own
  quotation marks escaped once; a JSON payload inside JSON inside JSON pays about three bytes a quotation mark. The
  detached layout pays only the first level, 92 bytes, since the submission text is written as it was signed.
- **Identifiers, 460 bytes.** The Version ID appears twice, in the sort key and the Version, the Object ID twice, in
  the Version and the submission, the Sequence twice, in the hash key and the submission, and the device's own ID three
  times, as Author, as Node and as its Key's owner: the store's seven in the Canonical form of 27, 40 or 53 characters,
  the submission's four in the Base64 form of 23, 35 or 46.
- **The signature, 113 bytes**, an Ed25519 value of 86 Base64 characters with its Key's ID.
- **The submission's fixed fields, 290 bytes**, and the field names, braces and quotation marks of the rest.

## 5. How long a 32 GB card lasts

A 32 GB card holds 32 × 10^9 bytes, less a little for the file system, and the store writes a file a day for each
series plus the journal, so there is no cluster waste worth counting. Nothing is compressed, though JSON of this shape
compresses five to ten times.

| What is kept                              | Bytes a day | Bytes a year | Years on 32 GB |
| ----------------------------------------- | ----------- | ------------ | -------------- |
| Everything, as the 0.6.0 format stores it | 15.0 MB     | 5.5 GB       | 5.8            |
| The device's four kinds alone             | 11.8 MB     | 4.3 GB       | 7.4            |
| The Tesla snapshot alone                  | 11.3 MB     | 4.1 GB       | 7.8            |

On the current model, with the records of Section 4 at the rates of Section 2, the device's four kinds measured and the
application's estimated with the same envelope:

| What is kept                                   | Bytes a day | Bytes a year | Years on 32 GB |
| ---------------------------------------------- | ----------- | ------------ | -------------- |
| Everything, on the current model               | 30.8 MB     | 11.2 GB      | 2.9            |
| The device's four kinds alone                  | 21.4 MB     | 7.8 GB       | 4.1            |
| The same, detached, as written to the card     | 19.6 MB     | 7.1 GB       | 4.5            |
| The same, had the device notarised its writes  | 27.3 MB     | 10.0 GB       | 3.2            |
| The device's payloads alone                    | 9.5 MB      | 3.5 GB       | 9.2            |

The envelope is 56 per cent of what the device stores, 1.8 times the 0.6.0 line for the same readings, and a
card which lasted the device's life now lasts 4.1 years. The envelope, not the readings, is where the design can save
space, and Section 4 says where: the escaping is a cost of carrying signed text as JSON strings inside JSON, which the
detached layout of records.md Section 8 avoids, 19.6 MB a day in place of 21.4 MB; a binary form of the IDs
(bruce-id.md Section 4.4) would save 35 of each 53 bytes more. A device which keeps only recent Volumes, leaving the
rest to a Replica, needs none of this.

## 6. Repeating the measurement

Count the lines and bytes of each kind's day files in the store for a run of complete days, divide by the days, and
take the payload as the `a` member of each line as compact JSON. The store's layout is described in the `AGENTS.md`
the application writes into its data directory. For Section 4, take the last device-written line of a day file of each
kind, build the record record-types.md Section 3 shows from it, with compact JSON, Base64 IDs in the submission and
Canonical ones in the store's fields, a Type 2 Object ID at the sort key's second, the real Content Hash and a signature
of 86 characters, and count the bytes of the result.
