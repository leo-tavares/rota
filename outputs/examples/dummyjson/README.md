# Try Rota with DummyJSON

1. [Download the DummyJSON collection](https://github.com/leo-tavares/rota/raw/refs/heads/main/outputs/examples/dummyjson/dummyjson.rota.json). If you cloned the repository, use `dummyjson.rota.json` in this folder.
2. In Rota, click **Import** and select the file. The collection comes with a **DummyJSON** environment already linked to it.
3. Open **DummyJSON → Browse products → List products** and click **Send**. Look for `200 OK` and five items in the `products` array. Under **Params**, change `limit` to `2` and send the request again to compare the results.

## Products and HTTP

You can run these ten requests in any order. DummyJSON simulates writes. PUT, PATCH, and DELETE target an existing product, initially ID `1`. A subsequent GET returns the original data. [DummyJSON product documentation](https://dummyjson.com/docs/products)

| Folder | Request | Expected result |
| --- | --- | --- |
| Browse products | GET · List products | `200`. Each product includes `id`, `title`, and `price`. The response also includes pagination details. |
| Browse products | GET · Search products | `200`. The initial search term is `phone`. Change `q` to try another search. |
| Browse products | GET · Get product by ID | `200`. Check the details for the selected product. |
| Simulate changes | POST · Create product | `201`. Look for a new `id` and the title `Rota Notebook`. |
| Simulate changes | PUT · Update product | `200`. Compare the title, price, and stock with the JSON in **Body**. |
| Simulate changes | PATCH · Update stock only | `200`. The response shows `stock` set to `4`. |
| Simulate changes | DELETE · Delete product | `200`. Check that `isDeleted` is `true` and `deletedOn` contains a timestamp. |
| Inspect HTTP | HEAD · Get response headers | `200` with an empty body. Open **Response → Headers** to find `Content-Type`. |
| Inspect HTTP | OPTIONS · Check PATCH support (CORS) | `204`. Look for `PATCH` in the `Access-Control-Allow-Methods` response header. |
| Inspect HTTP | GET · Get a missing product (404) | `404` is expected. The `message` field explains the error. |

To change values across requests, click **Manage** in the sidebar and select the **DummyJSON** environment. Edit `product_id` to choose a product, `limit` to change the page size, or `search_term` to change the search query.

## Authentication

Open **Authentication** to try DummyJSON’s public demo account, `emilys`. If you’ve used an earlier version of this collection, import the latest JSON file and open the new copy. [DummyJSON authentication documentation](https://dummyjson.com/docs/auth)

1. Send **Sign in with the demo account** (`POST /auth/login`). The `200` response includes `accessToken` and `refreshToken`.
2. Select the full value of `accessToken` in the JSON response. Right-click it and choose **Save to environment**. Confirm the variable name is `access_token` and click **Save**. Repeat for `refreshToken` using `refresh_token`. Rota marks both tokens as secret.
3. Send **Get my profile** (`GET /auth/me`). When Rota asks for permission to send the bearer token, verify that the origin is `https://dummyjson.com:443` and click **Authorize this origin**. Expect `200` and a `username` of `emilys`.
4. Send **Refresh session** (`POST /auth/refresh`). Save both tokens from the `200` response to the same variables, then send **Get my profile** again to confirm you still have access.

You can run both error cases at any time. **Sign in with an incorrect password** returns `400`. **Get profile without a token** returns `401`, even after a successful sign-in.
