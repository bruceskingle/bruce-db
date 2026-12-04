# Glossary

## 1. Introduction

- **Record**: a JSON document in the store, with an identifier, a payload and the fields the store acts on.
- **Object**: a thing with an identity which persists while its content changes, such as a meter's reading for one
  half hour as several devices report it.
- **Version**: one immutable value of an Object. A record is a Version.
- **Domain**: one owner's realm, whether a person's, a household's or an organisation's, holding the data of one or
  more applications. Validity is decided within a Domain, by its own Nodes, from its own records.
- **Principal**: an actor known to a Domain, with its own identifier: a person (a user Principal) or a device or
  installation of an application (a system Principal).
- **Security Context (SC)**: a set of Principals with permissions, within which Objects are held. Every Object is in
  exactly one.
- **Node**: a running copy of bruce-db with a store, such as a device, an application or a cloud replica. A trusted Node
  is one the Domain trusts to hold its records and to decide for it.
- **Perimeter**: the Domain's boundary of trust, formed by its trusted Nodes, through which every record enters once.
- **Shard**: one of several pieces into which a record is split for a Node which is not trusted with it, such that
  fewer than a threshold of the pieces reveal nothing of the record.
- **Replication**: the copying of records between Nodes, each pulling from a peer everything after the last change it
  saw.
