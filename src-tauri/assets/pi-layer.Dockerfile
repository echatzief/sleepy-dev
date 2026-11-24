# jobless-developer pi layer: adds pi (and its own Node runtime) on top of any base image.
ARG BASE_IMAGE
FROM ${BASE_IMAGE}

ARG PI_VERSION
USER root
COPY install-pi.sh /tmp/jd-install-pi.sh
RUN sh /tmp/jd-install-pi.sh "${PI_VERSION}" && rm -f /tmp/jd-install-pi.sh

WORKDIR /workspace
ENTRYPOINT []
CMD []
