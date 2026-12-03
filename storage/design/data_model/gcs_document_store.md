# GCS Document Store

## Purpose

`GcsDocumentRepository` reads the documents of the raw store from the objects of a GCS bucket,
through the GCS JSON API. It reads the same objects as a `FilesystemRepository` whose root is a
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

## Read

`get` downloads the document, then its metadata. It runs the same checks as the filesystem backend:
the key suffix, the document type and version, the size, and the SHA-256 digest. A missing document
returns `None`. A document without its metadata object fails.

GCS answers 404 for a missing bucket as for a missing object. So the first read of a repository
that finds no document asks GCS whether the bucket exists. A missing bucket fails with
`BackendError::UnreachableStorage`, as a missing root does in the filesystem backend. Later misses
send no check, so a run with many misses pays for one extra request.

## Errors

Each check that fails reports a `BackendError::FailedOperation`. Its reason is the text of the
filesystem reason, followed by the object name, such as
`Metadata file does not exist, Object: 'raw/sec/a.json.meta.json'`. A failed request reports the
error of `GcsClient`.

## See Also

- [`repository_listing.md`](repository_listing.md): the listing of the filesystem backend.
- [ADR 0091](../../../docs/adr/0091-store-location-scheme-picks-the-backend.md): a store location
  picks the backend by its scheme.
