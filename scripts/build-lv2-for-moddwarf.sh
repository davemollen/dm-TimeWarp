PLATFORM=moddwarf-new
CONTAINER_NAME="mpb_moddwarf-new"
MOD_PACKAGE_NAME=dm-timewarp
PLUGIN_NAME=dm-TimeWarp
MAKE_FILE_LOCATION=".github/workflows/$MOD_PACKAGE_NAME.mk"
BUILD_TARGET_LOCATION="scripts/out"

# Create docker image if needed
if docker image ls --format "{{.Repository}}" | grep -q "$CONTAINER_NAME"; then 
    echo "docker image exists"
else 
    echo "docker image does not exist"
fi

# Start or run the docker container
if docker ps -a --format "{{.Names}}" | grep -q "$CONTAINER_NAME"; then
    echo "starting"
    docker start "$CONTAINER_NAME"
else
    echo "running"
    docker run -d --name "$CONTAINER_NAME" -ti \
        -p 9000:9000 \
        -v "$(pwd)":/root/source \
        "$CONTAINER_NAME"
fi

# Add makefile to Docker container
docker exec -w /root/mod-plugin-builder/plugins/package $CONTAINER_NAME mkdir -p $MOD_PACKAGE_NAME
docker cp $MAKE_FILE_LOCATION $CONTAINER_NAME:/root/mod-plugin-builder/plugins/package/$MOD_PACKAGE_NAME

# Execute build
docker exec $CONTAINER_NAME ./build $PLATFORM $MOD_PACKAGE_NAME

# Copy build to the build target location
mkdir -p $BUILD_TARGET_LOCATION
docker cp $CONTAINER_NAME:/root/mod-workdir/$PLATFORM/plugins/$PLUGIN_NAME.lv2 $BUILD_TARGET_LOCATION

# Stop the docker container
echo "stopping the docker container"
docker stop "$CONTAINER_NAME"

# Remove the docker container
echo "removing the docker container"
docker rm "$CONTAINER_NAME"