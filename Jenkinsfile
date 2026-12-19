pipeline {
  agent any

  environment {
    REGISTRY = 'ghcr.io'
    OWNER    = 'jefrin26'
    IMAGE_NS = "${REGISTRY}/${OWNER}"
  }

  options {
    timestamps()
    disableConcurrentBuilds()
  }

  stages {
    stage('Checkout') {
      steps {
        checkout scm
      }
    }

    stage('Build and push images') {
      environment {
        // Jenkins credential (Username with password):
        //   username = GitHub username
        //   password = GitHub PAT with write:packages and read:packages
        GHCR = credentials('ghcr-credentials')
      }
      steps {
        sh '''
          set -eu

          TAG="$(git rev-parse --short HEAD)"
          echo "Building images with tag: ${TAG}"

          echo "$GHCR_PSW" | podman login "$REGISTRY" -u "$GHCR_USR" --password-stdin

          # nginx data plane (context: nginx/)
          podman build \
            -t "${IMAGE_NS}/nginz-nginx:latest" \
            -t "${IMAGE_NS}/nginz-nginx:${TAG}" \
            -f nginx/Dockerfile \
            nginx

          # control plane (context: repo root; builds Rust binary + web UI)
          podman build \
            -t "${IMAGE_NS}/nginz-control:latest" \
            -t "${IMAGE_NS}/nginz-control:${TAG}" \
            -f control/Dockerfile \
            .

          podman push "${IMAGE_NS}/nginz-nginx:latest"
          podman push "${IMAGE_NS}/nginz-nginx:${TAG}"
          podman push "${IMAGE_NS}/nginz-control:latest"
          podman push "${IMAGE_NS}/nginz-control:${TAG}"
        '''
      }
      post {
        always {
          sh 'podman logout "$REGISTRY" || true'
        }
      }
    }
  }
}
