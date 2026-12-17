# bruce-family-tree

An application for people researching their family history, built on bruce-db. This document gathers what is known so
far: the positions the design takes, draft requirements taken from the existing applications, the prior art on keeping
evidence apart from conclusions, GEDCOM, and the questions still open. It is a first draft, written on 13 Dec 2026.

## 1. Purpose

The first objective is a free replacement for the applications people use now, RootsMagic first, since it is what the
first user uses, and Ancestry, FamilySearch, MyHeritage and Findmypast as far as their trees go. It is also a test of
bruce-db: people, the records about them and the relationships between them refer to one another constantly, are
researched offline in record offices and churchyards, and are shared between researchers in different Domains.

## 2. Positions

These are the design's starting points, decided by Bruce.

1. **The data is a model of the real world:** people, their relationships to each other, and things about them.
2. **There is no valid universal identifier for a person,** so several records for the same real person are
   inevitable, and the design expects them rather than treating them as an error.
3. **Sources can be wrong.** A headstone, a church register or an official record can record something incorrectly.
4. **People make mistakes** when they record what a source says.
5. **The data is a set of observations about real people.** An observation can be of an event ("Bruce James Skingle
   was born on 25 April 1963"), of a relationship ("Mildred Skingle is the mother of Bruce Skingle"), or of another
   observation ("A headstone in the churchyard of St Mary's Church, Byfleet, says 'Charles Smith died 1st July
   1886…'").
6. **A relationship is never a bare fact.** A parent and child relationship between two people references the
   observations which imply it, and the relationship and the observations are always kept apart. Nothing says "A is a
   child of B because this database says so". When contradictory observations arise, what really happened can be
   reassessed from all the evidence.
7. **Stable, unique IDs are a key feature.** A GEDCOM file numbers its people from 1 within the file, so when a user
   imports another user's file every person gets a new ID and the old one is lost. After several imports, duplicate
   records of one real person cannot be reconciled, because nothing says where each came from. bruce-db's IDs are
   globally unique and survive copying, which is what is missing.

## 3. Draft requirements, from the existing applications

Taken from the applications' public documentation, by two research passes on 13 Dec 2026. Ancestry's, MyHeritage's and
Findmypast's own pages refused automated reading, so what is said of them comes from search summaries and reviews and
is marked *unverified*. Prices change often and are left out.

### 3.1. RootsMagic

RootsMagic 12 (October 2026) is a desktop application for Windows and macOS, bought once, with a free, limited edition,
RootsMagic Essentials. Sources: [features](https://rootsmagic.co.uk/about/features/),
[What's New in 12](https://help.rootsmagic.com/RM12/whats-new.html),
[11](https://help.rootsmagic.com/RM11/whats-new.html) and [10](https://help.rootsmagic.com/RM10/whats-new.html),
and the RootsMagic 9 help where 12's could not be read.

- **People and families:** about 60 fact types and user-defined ones; shared events with witnesses and other
  participants; named groups of people; pedigree, family, descendant, people and couple views, and a tree view.
- **Sources:** master sources with many citations; 18 source templates based on *Evidence Explained*, 4th edition,
  replacing over 400 older ones, which still work; a template language for custom templates; each citation gives a
  footnote, a short footnote and a bibliography entry.
- **Evidence:** each citation's quality, as original or derivative, firsthand or secondhand, and direct, indirect or
  negative evidence; a fact's proof status, including "Proposed", so that a theory is kept apart from a proven fact,
  with icons and report filters. This is the nearest any of the applications comes to separating evidence from
  conclusions; it has no personas and no proof arguments.
- **Other records:** places, repositories, media, notes with formatting, tasks, DNA matches (test, shared cM, the Leeds
  Method), health conditions, a relationship calculator.
- **Editing and searching:** copying facts between people, adding a fact to a group, rule-based searches saved as
  groups, search and replace, and a search across every text.
- **Duplicates:** an automatic merge, a duplicate search, and manual merging. Users report merges which lost or
  duplicated facts, and are told to back up first.
- **Other services:** hints from FamilySearch, Ancestry, MyHeritage and Findmypast; TreeShare with Ancestry, which
  compares a RootsMagic file with an Ancestry tree and lets the user take each change, reported as missing some
  changes and dropping citation detail.
- **Output:** over 100 reports and charts, including pedigree, fan, wall, hourglass and bow-tie charts; output as PDF,
  DOCX, XLSX, RTF, EPUB, Markdown, HTML, SVG and PNG; books; web sites.
- **Interchange:** GEDCOM 5.5 import and export, and Family Tree Maker's files. A unique ID per person, written as
  `_UID`, per its forums; not confirmed in its help. No GEDCOM 7.
- **Elsewhere:** runs from a flash drive; an iPhone and iPad app is listed, without detail.

### 3.2. The others

- **Ancestry** (*unverified*): online trees, public by default, with living people hidden; invited guests, contributors
  and editors; record hints; DNA, and ThruLines suggesting common ancestors; GEDCOM upload and download; no merging of
  trees; a mobile app. Records and DNA are paid for; a tree is free.
- **FamilySearch** (free): one collaborative tree of the world, not a private one; persons with facts, couple and
  child-and-parents relationships, the latter with a lineage (biological, adopted, guardianship, step); source
  references; memories (photographs, stories, documents, audio); living people seen only by whoever entered them, and
  private group trees; "possible duplicates" and merging; a public REST API in GEDCOM X. Sources:
  [the data model](https://developers.familysearch.org/main/docs/the-family-tree-data-model),
  [GEDCOM X](https://developers.familysearch.org/main/docs/gedcom-x).
- **MyHeritage** (*unverified*): a free desktop program, Family Tree Builder, and an online tree free to 250 people;
  Smart Matches, paid to use; DNA.
- **Findmypast** (*unverified*): a free online tree with hints from its records; GEDCOM import, without hints for what
  was imported.
- **Gramps** (free, GPL-2.0-or-later): a desktop application, and Gramps Web
  ([features](https://www.grampsweb.org/features/)). Person, Family, Event, Place, Source, Citation, Repository, Note,
  Media and Tag; place hierarchies; several calendars; merging duplicates; full revision history with undo; a private
  flag on any record, down to one name, filtered at the database; users with roles; research tasks kept as sources.
  Being GPL, Gramps is read for ideas only; none of its code or text may be used.
- **Family Historian** (Windows): source-driven entry, where the user works from a source and adds facts from it;
  *Evidence Explained* templates; GEDCOM 5.5.1 and 7 with GEDZIP.
- **Family Tree Maker**: the one desktop application which syncs both ways with Ancestry.

### 3.3. What the requirements come to

A free replacement needs, at least: people, families, events, places, sources and citations, repositories, media, notes
and tasks; source templates based on *Evidence Explained*, with each citation's quality; living people kept private;
merging duplicates with a preview and an undo; searching; charts and reports; GEDCOM import and export; working offline;
and a phone or tablet. Hints from record collections and syncing with the online services come later, if at all. The
positions of Section 2 go further than every application above: none keeps observations apart from conclusions
throughout, and none keeps an imported person's identity.

## 4. Prior art on evidence and conclusions

- **The GENTECH Genealogical Data Model** (1998, revised 2000) is the one model which puts the analysis of evidence at
  its centre. A *persona* is "that part of a source that addresses a particular person"; an *assertion* "records the act
  of analyzing evidence and coming to a conclusion about that evidence"; a source can be a hierarchy of sources.
  Personas can be combined into composite personas, which is identification: the conclusion that several personas are
  one person. ([Eastman's 1998 summary](https://archive.fhiso.org/BetterGEDCOM/GenTech%20Data%20Model.html); the
  specification itself could not be read.)
- **GEDCOM X**, FamilySearch's model, defines its facts, names and genders as *conclusions* with source references,
  but its own specification leaves its evidence model to be written. Whether it has personas is not confirmed.
- **The Genealogical Proof Standard** of the Board for Certification of Genealogists asks for reasonably exhaustive
  research, complete citations, analysis and correlation, the resolution of conflicting evidence, and a soundly
  reasoned, written conclusion.
- **Evidence Explained** (Elizabeth Shown Mills) classifies a source as original or derivative, its information as
  primary or secondary, by whether the informant witnessed the event, and evidence as direct, indirect or negative.
  "Evidence does not exist in the absence of a question": evidence is information weighed for a particular question.

Section 2's positions are close to GENTECH's: an observation is the part of a source about one person or one
relationship, much as a persona is, and a relationship is an assertion citing observations. Section 2 adds
observations of observations, such as a transcription of a headstone, which GENTECH's hierarchy of sources partly
covers.

## 5. GEDCOM

### 5.1. The versions

- **GEDCOM 5.5.1** (1999) is what nearly every application reads and writes. Its records are individuals (`INDI`),
  families (`FAM`), sources (`SOUR`), repositories (`REPO`), media (`OBJE`), notes (`NOTE`) and submitters (`SUBM`). A
  family joins a husband, a wife and children, and each individual points to the families it is a child or a spouse in
  (`FAMC`, `FAMS`). A citation can carry a page and a quality (`PAGE`, `QUAY`). Tags starting `_` are extensions.
- **GEDCOM 7.0** (2021) is UTF-8 only, removes line length limits, declares its extensions in the header (`SCHMA`),
  adds shared notes (`SNOTE`) and a zip format with media (GEDZIP), and defines identifiers (Section 5.2). Support is
  patchy: Family Historian has it; RootsMagic and MyHeritage are listed by FamilySearch as "TBD"
  ([implementation progress](https://www.familysearch.org/en/GEDCOM/implementation-progress)).

The 5.5.1 specification's own text could not be read by the research pass, so the summary above of its records is
from secondary sources and is to be checked against it before any code is written.

### 5.2. Identifiers

- **Cross-references** such as `@I1@` identify a record within one file only, and are made afresh on every export
  ([Tamura Jones, The _UID Tag](https://www.tamurajones.net/The_UIDTag.xhtml)). This is the problem of Section 2,
  position 7.
- **`_UID`** is a common extension, written by RootsMagic, Legacy, Family Historian, MyHeritage's Family Tree Builder,
  Ancestral Quest and others: usually 32 hexadecimal digits and a 4 digit checksum, with variants. Ancestry writes
  `UID`, without the underscore, and is reported to drop the values on a round trip.
- **GEDCOM 7's `UID`** is "a globally-unique identifier of the superstructure, to be preserved across edits": it
  identifies the *record*. Its **`EXID`** is "an identifier for the subject of the superstructure", kept by an
  external authority named in its `TYPE`, and "structures with the same EXID may have originated independently": it
  identifies the *thing the record is about*. ([UID](https://gedcom.io/terms/v7/UID),
  [EXID](https://gedcom.io/terms/v7/EXID).)

The two are the distinction of Section 2: an observation's record has an identity of its own, and is about a real
person who has none.

### 5.3. Importing

GEDCOM's types are conclusions, not observations: an `INDI` with a birth date says the submitter concluded this person
was born then. So an imported file is itself a source. The proposal is that an import:

- records the file as a source, with who submitted it and when, and its own identifier if it has one;
- turns each individual into a persona of that source, and each fact, family and citation into an observation *of*
  the submitter's conclusion, citing the file and, through it, the sources the submitter cited;
- keeps each record's `_UID`, `UID` or `EXID` on its persona, so that a second import of the same person, from the same
  researcher or another, can be recognised without guessing;
- concludes nothing itself: whether an imported persona is a person already in the tree is the researcher's
  identification, made after the import, which can be undone.

Re-importing an updated file from the same researcher then adds only what is new, and two researchers' files about the
same family sit side by side as two sets of observations until someone concludes they agree.

## 6. A first sketch of the records

Not decided; written to find out what bruce-db must do.

- **Source:** a thing observed, such as a register, a certificate, a census page, a headstone, a book or a GEDCOM
  file; possibly part of a larger source, and possibly a derivative of another, such as a transcription.
- **Observation:** one statement read from a source by a named researcher, at a place in it, as written, with what it
  is about (an event, a fact, a relationship, or another observation), and its quality in *Evidence Explained*'s terms.
- **Persona:** a person as one source presents them, named as written; observations are about personas.
- **Person:** a real individual, as concluded: an identification grouping personas, citing why.
- **Relationship:** a conclusion that two persons are, for example, parent and child, citing the observations which
  imply it, with its reasoning; never written without them.
- **Media:** scans and photographs, as bruce-db Blobs, referenced by sources and observations.

Every conclusion is a record authored by a researcher. Two researchers may hold different conclusions about the same
personas, each in their own Versions, and a merge of duplicates is a conclusion too: it adds an identification, and
undoing it is a later Version, so nothing is lost.

Questions this raises for bruce-db, to be answered with the records:

- A relationship cites observations, which may be in another researcher's Domain. This raised the question of how a
  record is found from its ID alone; the answer is the index by ID, Rule 6 (records.md Section 2.7).
- A researcher at a record office or churchyard works offline on a phone or tablet: the Client Node of the offline
  writing design, with its own sub-Block.
- Data is shared directly between people, each holding a copy of what they may read (Section 8), so a researcher's
  Client Node must hold another Domain's records and resolve references into them locally.

## 7. Bruce's answers, 13 Dec 2026

- **Who sees what** is decided by Security Contexts. Collaboration is wanted: two researchers, such as two sisters,
  where one says "I have found this, which suggests A and B are one person, despite their different dates of birth",
  and the other agrees or does not. A separate view of the agreed model, beside the rest, would be good.
- **Sharing and disagreeing:** two users MUST be able to share data read only, disagree, and each see the tree as they
  believe it to be, without any data ever being destroyed; Versions may matter here.
- **No website:** data is shared directly between individuals, so a website's notion of "private" does not apply. The
  design is to keep its users within the UK data protection law's exemption for purely personal or household activity,
  and to avoid anyone becoming a data controller for others' data; no central service holds anyone's tree.
- **Platforms:** the first user uses RootsMagic on a Mac with its phone app. The phone may hold a partial copy, with
  small copies of images; what matters most is capturing new data offline on the phone. An iPad showing the tree with
  pictures would be good.
- **Existing data:** its size is not known; a trial GEDCOM import is an early step. Reading RootsMagic's own file is a
  nice to have.
- **Other services:** using the online services would be good, and so would AI assistance through the Claude API.
- **DNA** is in scope but not a priority; a start is recording Ancestry's emails announcing a new Nth cousin.
- **Output:** no particular charts. The aim is a nicer printed chart and a better interactive explorer than the
  existing applications have. RootsMagic's interface is an old style Windows interface, and the aim is to do clearly
  better. Gravity charts, a network whose more distant nodes get smaller and smaller as one scrolls through it, may fit
  well, and new ideas are wanted.

## 8. Collaboration

**Each researcher has their own Domain,** on their own devices. A researcher shares with another by making them a
member, with Read, of the Security Contexts which hold what they share; the other's Client Nodes then replicate those
records and hold them as written. Nothing is copied into the reader's Domain and nothing is published; each holds
their own work and a copy of what others let them read.

**Observations are shared; conclusions belong to whoever drew them.** An observation, once recorded, is a fact about a
source, and anyone who can read it can cite it. A conclusion, such as "these two personas are one person" or "A is B's
mother", is a record authored by one researcher in their own Domain, citing observations in their own Domain or in
others' they can read. A researcher who disagrees writes a conclusion of their own; neither can change the other's.

**Agreeing is a record too.** A researcher can propose a conclusion to another, who answers with an Agreement or a
Dissent, citing the conclusion's Version and, if they wish, their own observations. A later Version of the conclusion
does not carry the agreement with it, since what was agreed was the earlier one.

**Three views of one tree**, from the same records:

- **as I believe it:** every observation I can read, with my conclusions;
- **as she believes it:** the same observations, with hers;
- **agreed:** only the conclusions both of us hold, by having written it or agreed to it, with everything else shown
  as open.

**Nothing is destroyed.** A changed conclusion is a new Version and the old one is kept; a merge of duplicates is an
identification, undone by a later Version; a withdrawn observation is a Version saying so, with the reason. Where two
researchers' Versions of one shared Object conflict, which arises only in an SC both may write, the Sequence's
ConflictResolutionPolicy keeps both.

**What this asks of bruce-db:**

- References across Domains: a conclusion in one Domain cites observations in another by their IDs, and the reader
  finds them through the index by ID of its own copy (records.md Section 2.7); an ID issued twice is an Incident
  (exceptions.md), never silently resolved.
- A Client Node holding Read on another Domain's SCs, replicating them, as Peering and Foreign Members provide.
- Proposal, Agreement and Dissent may be bruce-db's own Proposals (records.md Section 7) or the application's records;
  to be decided with the records.

## 9. Phones and tablets

- **The phone captures offline:** a photograph of a headstone or a register page, the observations read from it, and
  new personas, written as pending records with IDs from the phone's own sub-Block, and sent when it reaches its
  owner's Trusted Node.
- **A partial copy:** the phone holds the records it is told to and small copies of images. A scan is kept as Blobs
  of several sizes, so that a phone replicates the small ones and fetches the original only when asked; bruce-db needs
  a way for a Node to replicate some of a Sequence's Blobs and not others.
- **The iPad** shows the tree with pictures, from the same partial copy.
- **The Mac** holds everything.
- By Bruce's standards the iPhone, iPad and Mac applications are SwiftUI, using bruce-db, which is Rust, through a thin
  foreign function interface; to be confirmed when the application starts.

## 10. Other services and AI

- **FamilySearch** has a free public API in GEDCOM X, so searching its records, and reading persons from its tree, can
  be built. What is read from it is a source, and its persons are personas, like a GEDCOM import's.
- **Ancestry** has no public API found; its data comes in by GEDCOM and by what the user records.
- **AI assistance,** through the Claude API, where the user asks for it:
  - reading a photograph of a register, a certificate or a headstone, and proposing the observations in it, as
    written, for the researcher to check;
  - suggesting that two personas may be one person, with the evidence for and against;
  - drafting a proof argument for a conclusion from its observations, in the Genealogical Proof Standard's terms;
  - finding conflicts: observations which cannot all be true.
- **What an AI proposes is never a conclusion.** It is recorded as made by an Actor acting for the researcher, which
  bruce-db's Delegations provide, and stays a proposal until the researcher accepts it, so that it is always visible
  which records a person checked and which a program wrote.

## 11. DNA

A DNA match is an observation like any other: its source is the service's report, such as Ancestry's email of a new
Nth cousin, with the predicted relationship and shared centimorgans; its personas are the two testers. A conclusion
linking it to the tree cites it as it would a register. Analysis, such as clustering matches, comes later.

## 12. Ideas for the interface

First thoughts, to be developed:

- **Focus and context:** the person chosen in the middle, large, with their photograph; relatives around them,
  smaller with each step away, as a gravity chart does; moving to another person glides the whole network there, so
  that the user never loses their place.
- **Belief made visible:** in the tree, a relationship which is agreed drawn solid, one only I hold dashed, one only
  she holds in her colour, and one contested marked; a switch between my view, hers and the agreed one.
- **Evidence beside every fact:** clicking a date shows every observation of it, side by side, each with its source,
  its image and its quality, so that two dates of birth are seen together with why each was recorded.
- **Research questions:** *Evidence Explained* says evidence exists only for a question, and the Genealogical Proof
  Standard is about answering one. A question, such as "who were Charles Smith's parents?", could be a record of its
  own, gathering the observations and conclusions about it, and showing what is still open.
- **A family in time and place:** a time slider showing who was alive in a given year and where they lived, on a map,
  with households moving between censuses.
- **Capture from the source:** on the phone, start from the photograph, mark each name on it, and the personas and
  observations follow, the way Family Historian starts from the source.
- **Printed charts** drawn as vectors to a large page, with photographs and good type, from the same view the user is
  looking at.

## 13. Not yet checked

The research passes could not read: the GEDCOM 5.5.1 specification; GEDCOM 7's `REFN` and GEDZIP; GEDCOM X's personas
and identifiers; GENTECH's specification; RootsMagic 12's help beyond What's New; Ancestry's, MyHeritage's and
Findmypast's own pages; and the Gramps manual. These are to be read before the records are designed.
