# GCS Document Store

## Purpose

`GcsDocumentRepository` stores the documents of the raw store as objects of a GCS bucket, through
the GCS JSON API. It reads and writes the same objects as a `FilesystemRepository` whose root is a
mount of the bucket. So a run can switch the raw store between the mount and the API, and the stored
documents stay readable.

The module lives in `storage/src/implementations/repository/gcs_document/`. Only the feature `gcs`
compiles it ([ADR 0040](../../../docs/adr/0040-gcs-backend-in-storage.md)).

## Object Layout

The layout is the file layout of the filesystem backend, with the prefix as the root.

| Item | Filesystem backend | GCS backend |
| ---- | ------------------ | ----------- |
| Root | A directory, such as `/mnt/raw` | A bucket and a prefix, such as `gs://bucket/raw` |
| Document | `<root>/<key>` | Object `<prefix>/<key>` |
| Metadata | `<root>/<key>.meta.json` | Object `<prefix>/<key>.meta.json` |
| Metadata content | `DocumentMetadata` as pretty JSON | The same bytes |

The key text uses `/` between its components. An empty prefix puts the documents at the root of the
bucket. Cloud Storage FUSE maps a file path below the mount point to the object of the same name, so
the mount and the API see the same objects.

## Write

`persist` runs these steps:

1. Check the record before any request: the key must not end in `.meta.json`, the metadata must
   hold the document type and version of the repository, and the bytes must have the size and the
   SHA-256 digest the metadata names.
2. Download the stored metadata. If it equals the new metadata outside the run fields, and the
   stored document has the new digest, stop. The stored run fields then still name the first run
   that wrote the bytes. The filesystem backend follows the same rule.
3. Upload the metadata, then the document. Neither upload carries a generation precondition, so
   each upload replaces the stored object. Each upload carries the CRC32C of its bytes.

GCS makes each upload visible in one step. A reader sees the old object or the new one. Between the
two uploads, a reader can see new metadata beside the old document. A read then fails its size or
digest check. If the document upload fails, the new metadata stays until the next write of the key
succeeds. The next write repairs the pair, because the stored document fails the digest check of
step 2.

The metadata goes first for two reasons:

- A document on GCS always has its metadata, as on the filesystem backend. A listing then finds
  every key that a write touched. `ListedDocument::metadata_modified_at` gives the time the write
  started, and a reader waits a grace period from it before it counts a missing or short document as
  a fault.
- A first write that fails leaves metadata without a document. A listing reports it as
  `StoredDocument::Missing`, and the next write repairs it. Document first would leave a document
  without metadata, which no listing finds.

Step 2 downloads the whole stored document and checks its SHA-256 digest, the digest the metadata
names. A check of the `md5Hash` of the object needs a second hash of the new bytes. A composite
object carries no `md5Hash`. A write whose stored metadata differs sends no download of
the document.

Two runs that write one key at once both succeed, and the last upload of each object wins. If the
uploads interleave, one run's metadata can stay beside the other run's document, until the next
write. The raw store has one writer per key, so the backend does not guard against this case.

## Read

`get` downloads the document, then its metadata. It runs the same checks as the filesystem backend:
the key suffix, the document type and version, the size, and the SHA-256 digest. A missing document
returns `None`. A document without its metadata object fails.

GCS answers 404 for a missing bucket as for a missing object. So a read that finds no document
asks GCS whether the bucket exists, unless an earlier read of the repository found the bucket. A
missing bucket fails with `BackendError::UnreachableStorage`, as a missing root does in the
filesystem backend. A repository sends the check until a read finds the bucket. Reads that run in
parallel before then can each send one.

The check lists at most one object of the bucket. So it needs `storage.objects.list`, which the
object roles `objectViewer`, `objectUser`, and `objectAdmin` hold. It needs no bucket permission. A
write to a missing bucket fails on its first upload.

## List

`ListRepository` lists the keys under a `KeyPrefix` in the same order and with the same rules as the
filesystem backend: sorted by the bytes of the key text, each key once, and only keys with a
metadata object. `list_keys` also skips metadata without its document. `list` yields it as
`StoredDocument::Missing`.

The filesystem backend walks one directory at a time. GCS has no directories. It lists every name
under the prefix, one page at a time, in byte order. The metadata name of a key is the key text with
`.meta.json` appended, so other names can sort between a document and its metadata:

```text
raw/sec/a.json
raw/sec/a.json.bak
raw/sec/a.json.bak.meta.json
raw/sec/a.json.meta.json
```

So the listing holds each key until no later name can change it. A later name adds its own text as a
key, which sorts after the current name. A later metadata name adds its text without `.meta.json`.
That text sorts before the current name only if it is a prefix `P` of the current name with
`P.meta.json` after the current name. The listing releases each held key below the shortest such
prefix. A prefix shorter than the listed directory cannot be a key, so the listing skips it.

The listing holds the keys under the shortest such prefix. A name below the listed directory can
hold a character that sorts before `.`, such as `-`. Then the listing holds every key under that
name. It releases them when it lists a name outside it. For example, a listing of the root holds
every key under `sec/daily-index/`, because `sec/daily.meta.json` sorts after those names and can
still come. A listing of `sec/daily-index` releases its keys one by one, unless a name directly
below it starts with such a character.

`list` downloads the metadata object of each key, at most 16 at once, and keeps the order of
`list_keys`. The size of the document comes from the listing. `metadata_modified_at` is the
`updated` time of the metadata object, which the listing also returns. A listing never downloads a
document.

## Identity

Two repositories are equal if they name the same bucket, the same prefix, and the same access, as
two `FilesystemRepository` values with the same root and access are. `Display` and `Serialize`
show the location and the access, as `GCS repository at 'gs://bucket/raw' (Write)`. They leave out
the token source and the storage URL. So a state context can hold the repository and log it.
The storage URL is not part of the identity, because all clients of a run share one storage URL.

`reader` returns a repository with `Read` access at the same location. It shares the client, so
it opens no new connection.

## Errors

Each check that fails reports a `BackendError::FailedOperation`. Its reason is the text of the
filesystem reason, followed by the object name, such as
`Metadata file does not exist, Object: 'raw/sec/a.json.meta.json'`. A failed request reports the
error of `GcsClient`.

## See Also

- [`document_store.md`](document_store.md): the store that holds this repository or a
  `FilesystemRepository` behind one type.
- [`repository_listing.md`](repository_listing.md): the listing trait and the listing of the
  filesystem backend.
- [ADR 0091](../../../docs/adr/0091-store-location-scheme-picks-the-backend.md): a store location
  picks the backend by its scheme.
