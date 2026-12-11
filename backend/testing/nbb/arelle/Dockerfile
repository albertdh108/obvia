# Arelle (https://arelle.org), the open-source XBRL processor, to check the
# annual-account XBRL files against the CBSO taxonomy of the National Bank.
# Build: docker build -t obvia-arelle backend/testing/nbb/arelle
FROM python:3.12-slim
RUN pip install --no-cache-dir arelle-release
ENTRYPOINT ["arelleCmdLine"]
