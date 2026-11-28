"""ORIGIN data pipeline: acquisition, preprocessing, training, evaluation.

The pipeline is a set of workers over one SQLite database:

    acquire  -> posts, downloads, manifest rows
    prepare  -> samples (bucketed image + caption), latent-ready
    train    -> checkpoints
    evaluate -> best checkpoint
    serve    -> trained checkpoint behind HTTP for the ORIGIN server
    serve-ui -> monitoring dashboard

Every worker is restartable: its progress is a row in the database, never a
value in memory. Killing any worker loses at most the item it was holding.
"""

__version__ = "1.0.0"
